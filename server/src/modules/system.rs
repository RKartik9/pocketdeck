//! Power actions (logind / GNOME screensaver) and brightness.
use anyhow::{Result, anyhow, bail};
use serde::Serialize;
use std::path::PathBuf;
use tokio::process::Command;
use zbus::Connection;

pub async fn lock(session: &Connection) -> Result<()> {
    // GNOME first, then the generic freedesktop screensaver, then logind.
    for (dest, path, iface) in [
        ("org.gnome.ScreenSaver", "/org/gnome/ScreenSaver", "org.gnome.ScreenSaver"),
        ("org.freedesktop.ScreenSaver", "/org/freedesktop/ScreenSaver", "org.freedesktop.ScreenSaver"),
    ] {
        if session.call_method(Some(dest), path, Some(iface), "Lock", &()).await.is_ok() {
            return Ok(());
        }
    }
    let st = Command::new("loginctl").arg("lock-session").status().await?;
    if !st.success() {
        bail!("loginctl lock-session failed");
    }
    Ok(())
}

pub async fn power(action: &str) -> Result<()> {
    let method = match action {
        "suspend" => "Suspend",
        "reboot" => "Reboot",
        "poweroff" => "PowerOff",
        "hibernate" => "Hibernate",
        other => bail!("unknown power action {other}"),
    };
    let sys = Connection::system().await?;
    sys.call_method(
        Some("org.freedesktop.login1"),
        "/org/freedesktop/login1",
        Some("org.freedesktop.login1.Manager"),
        method,
        &(false,),
    )
    .await
    .map_err(|e| anyhow!("{method}: {e}"))?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Brightness {
    /// 0..=100
    pub value: u32,
    /// "backlight", "ddc" or "xrandr" (software dimming)
    pub method: String,
}

fn backlight_dir() -> Option<PathBuf> {
    std::fs::read_dir("/sys/class/backlight").ok()?.flatten().map(|e| e.path()).next()
}

fn read_num(p: PathBuf) -> Option<u64> {
    std::fs::read_to_string(p).ok()?.trim().parse().ok()
}

async fn ddc_get() -> Option<u32> {
    let out = Command::new("ddcutil").args(["getvcp", "10", "--brief"]).output().await.ok()?;
    // "VCP 10 C 50 100"
    let s = String::from_utf8_lossy(&out.stdout);
    let parts: Vec<&str> = s.split_whitespace().collect();
    let (cur, max): (u32, u32) = (parts.get(3)?.parse().ok()?, parts.get(4)?.parse().ok()?);
    (max > 0).then(|| cur * 100 / max)
}

async fn xrandr_outputs() -> Vec<String> {
    let Ok(out) = Command::new("xrandr").arg("--query").output().await else { return vec![] };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| l.contains(" connected"))
        .filter_map(|l| l.split_whitespace().next().map(str::to_string))
        .collect()
}

async fn xrandr_get() -> Option<u32> {
    let out = Command::new("xrandr").arg("--verbose").output().await.ok()?;
    let s = String::from_utf8_lossy(&out.stdout);
    let v: f32 = s.lines().find_map(|l| l.trim().strip_prefix("Brightness:"))?.trim().parse().ok()?;
    Some((v * 100.0).round() as u32)
}

pub async fn get_brightness() -> Option<Brightness> {
    if let Some(dir) = backlight_dir() {
        let (cur, max) = (read_num(dir.join("brightness"))?, read_num(dir.join("max_brightness"))?);
        if let Some(v) = (cur * 100).checked_div(max) {
            return Some(Brightness { value: v as u32, method: "backlight".into() });
        }
    }
    if let Some(v) = ddc_get().await {
        return Some(Brightness { value: v, method: "ddc".into() });
    }
    xrandr_get().await.map(|v| Brightness { value: v, method: "xrandr".into() })
}

pub async fn set_brightness(method: &str, value: u32) -> Result<()> {
    let value = value.min(100);
    match method {
        "backlight" => {
            let dir = backlight_dir().ok_or_else(|| anyhow!("no backlight"))?;
            let name = dir.file_name().unwrap().to_string_lossy().to_string();
            let max = read_num(dir.join("max_brightness")).unwrap_or(100);
            let raw = (max * value.max(1) as u64 / 100) as u32;
            let sys = Connection::system().await?;
            sys.call_method(
                Some("org.freedesktop.login1"),
                "/org/freedesktop/login1/session/auto",
                Some("org.freedesktop.login1.Session"),
                "SetBrightness",
                &("backlight", name.as_str(), raw),
            )
            .await?;
        }
        "ddc" => {
            let st = Command::new("ddcutil").args(["setvcp", "10", &value.to_string()]).status().await?;
            if !st.success() {
                bail!("ddcutil setvcp failed");
            }
        }
        _ => {
            // Software dimming: never go fully black.
            let level = format!("{:.2}", value.max(20) as f32 / 100.0);
            for out in xrandr_outputs().await {
                Command::new("xrandr").args(["--output", &out, "--brightness", &level]).status().await?;
            }
        }
    }
    Ok(())
}
