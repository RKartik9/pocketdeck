//! Windows power actions and brightness: WMI for a laptop panel, DDC/CI for external monitors.
use super::Brightness;
use crate::platform::{Session, win::{CREATE_NO_WINDOW, blocking}};
use anyhow::{Result, anyhow, bail};
use windows::{
    Win32::{
        Devices::Display::{
            DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
            GetPhysicalMonitorsFromHMONITOR, PHYSICAL_MONITOR, SetMonitorBrightness,
        },
        Foundation::{LPARAM, RECT},
        Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR},
        System::{Power::SetSuspendState, Shutdown::LockWorkStation},
    },
    core::BOOL,
};

pub async fn lock(_session: &Session) -> Result<()> {
    unsafe { LockWorkStation()? };
    Ok(())
}

pub async fn power(action: &str) -> Result<()> {
    match action {
        "suspend" | "hibernate" => {
            let hibernate = action == "hibernate";
            let action = action.to_string();
            // SetSuspendState returns only after the PC wakes up, so don't wait for it.
            tokio::task::spawn_blocking(move || unsafe {
                if !SetSuspendState(hibernate, false, false) {
                    tracing::warn!("{action} failed: {}", std::io::Error::last_os_error());
                }
            });
            Ok(())
        }
        "reboot" => shutdown("/r").await,
        "poweroff" => shutdown("/s").await,
        other => bail!("unknown power action {other}"),
    }
}

async fn shutdown(flag: &str) -> Result<()> {
    let st = tokio::process::Command::new("shutdown").args([flag, "/t", "0"]).creation_flags(CREATE_NO_WINDOW).status().await?;
    if !st.success() {
        bail!("shutdown {flag} failed");
    }
    Ok(())
}

async fn powershell(script: &str) -> Result<String> {
    let out = tokio::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .await?;
    if !out.status.success() {
        bail!("{}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Built-in laptop panel, through WMI. Desktops have no WmiMonitorBrightness instance.
async fn wmi_get() -> Option<u32> {
    powershell(
        "(Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightness -ErrorAction Stop | Select-Object -First 1).CurrentBrightness",
    )
    .await
    .ok()?
    .parse()
    .ok()
}

async fn wmi_set(value: u32) -> Result<()> {
    powershell(&format!(
        "Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods -ErrorAction Stop | \
         Invoke-CimMethod -MethodName WmiSetBrightness -Arguments @{{Timeout=1; Brightness=[byte]{value}}} | Out-Null"
    ))
    .await
    .map(drop)
}

unsafe extern "system" fn collect_monitor(h: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
    unsafe { (*(data.0 as *mut Vec<HMONITOR>)).push(h) };
    true.into()
}

/// Call `f(handle, min, current, max)` for every external monitor that answers DDC/CI.
fn each_ddc_monitor(mut f: impl FnMut(&PHYSICAL_MONITOR, u32, u32, u32)) -> Result<usize> {
    let mut handles: Vec<HMONITOR> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(collect_monitor), LPARAM(&mut handles as *mut _ as isize));
    }
    let mut n = 0;
    for h in handles {
        let mut count = 0u32;
        if unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(h, &mut count) }.is_err() || count == 0 {
            continue;
        }
        let mut phys = vec![PHYSICAL_MONITOR::default(); count as usize];
        if unsafe { GetPhysicalMonitorsFromHMONITOR(h, &mut phys) }.is_err() {
            continue;
        }
        for p in &phys {
            let (mut min, mut cur, mut max) = (0u32, 0u32, 0u32);
            if unsafe { GetMonitorBrightness(p.hPhysicalMonitor, &mut min, &mut cur, &mut max) } != 0 && max > min {
                f(p, min, cur, max);
                n += 1;
            }
        }
        let _ = unsafe { DestroyPhysicalMonitors(&phys) };
    }
    Ok(n)
}

async fn ddc_get() -> Option<u32> {
    blocking(|| {
        let mut first = None;
        each_ddc_monitor(|_, min, cur, max| {
            first.get_or_insert((cur.saturating_sub(min)) * 100 / (max - min));
        })?;
        first.ok_or_else(|| anyhow!("no DDC/CI monitor"))
    })
    .await
    .ok()
}

async fn ddc_set(value: u32) -> Result<()> {
    let n = blocking(move || {
        each_ddc_monitor(|p, min, _, max| unsafe {
            SetMonitorBrightness(p.hPhysicalMonitor, min + value * (max - min) / 100);
        })
    })
    .await?;
    if n == 0 {
        bail!("no monitor accepted the brightness change");
    }
    Ok(())
}

pub async fn get_brightness() -> Option<Brightness> {
    if let Some(v) = wmi_get().await {
        return Some(Brightness { value: v.min(100), method: "wmi".into() });
    }
    ddc_get().await.map(|v| Brightness { value: v, method: "ddc".into() })
}

pub async fn set_brightness(method: &str, value: u32) -> Result<()> {
    let value = value.clamp(1, 100);
    match method {
        "wmi" => wmi_set(value).await,
        "ddc" => ddc_set(value).await,
        other => bail!("unknown brightness method {other}"),
    }
}
