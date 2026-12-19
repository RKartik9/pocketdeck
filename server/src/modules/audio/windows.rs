//! Windows audio through Core Audio: endpoint volume for the master and mic,
//! audio sessions for per-app volume, and IPolicyConfig to change the default output.
use super::{AppStream, AudioState, Sink};
use crate::platform::win::{blocking, take_pwstr};
use anyhow::{Result, anyhow};
use std::time::Duration;
use windows::{
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Foundation::{CloseHandle, S_OK},
        Media::Audio::{
            AudioSessionStateExpired, DEVICE_STATE_ACTIVE, Endpoints::IAudioEndpointVolume, IAudioSessionControl2,
            IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, eCapture,
            eCommunications, eConsole, eMultimedia, eRender,
        },
        System::{
            Com::{CLSCTX_ALL, CoCreateInstance, STGM_READ, StructuredStorage::PropVariantToStringAlloc},
            Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
        },
    },
    core::{GUID, HSTRING, Interface, PCWSTR, PWSTR},
};

/// Windows caps session volume at 100%.
const MAX_VOLUME: u32 = 100;

mod policy {
    #![allow(non_snake_case)]
    use std::ffi::c_void;
    use windows::{Win32::Media::Audio::ERole, core::{HRESULT, PCWSTR}};
    use windows_core::{IUnknown, IUnknown_Vtbl, interface};

    /// Undocumented but stable since Windows 7; it's what the Sound control panel uses.
    #[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
    pub unsafe trait IPolicyConfig: IUnknown {
        fn GetMixFormat(&self, id: PCWSTR, format: *mut *mut c_void) -> HRESULT;
        fn GetDeviceFormat(&self, id: PCWSTR, default: i32, format: *mut *mut c_void) -> HRESULT;
        fn ResetDeviceFormat(&self, id: PCWSTR) -> HRESULT;
        fn SetDeviceFormat(&self, id: PCWSTR, endpoint: *mut c_void, mix: *mut c_void) -> HRESULT;
        fn GetProcessingPeriod(&self, id: PCWSTR, default: i32, period: *mut i64, min: *mut i64) -> HRESULT;
        fn SetProcessingPeriod(&self, id: PCWSTR, period: *mut i64) -> HRESULT;
        fn GetShareMode(&self, id: PCWSTR, mode: *mut c_void) -> HRESULT;
        fn SetShareMode(&self, id: PCWSTR, mode: *mut c_void) -> HRESULT;
        fn GetPropertyValue(&self, id: PCWSTR, fx: i32, key: *const c_void, value: *mut c_void) -> HRESULT;
        fn SetPropertyValue(&self, id: PCWSTR, fx: i32, key: *const c_void, value: *mut c_void) -> HRESULT;
        fn SetDefaultEndpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
        fn SetEndpointVisibility(&self, id: PCWSTR, visible: i32) -> HRESULT;
    }

    /// The macro makes the methods private to this module.
    pub unsafe fn set_default_endpoint(p: &IPolicyConfig, id: PCWSTR, role: ERole) -> HRESULT {
        unsafe { p.SetDefaultEndpoint(id, role) }
    }
}
use policy::IPolicyConfig;

const CLSID_POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

fn pct(v: f32) -> u32 {
    (v * 100.0).round().clamp(0.0, 100.0) as u32
}

fn enumerator() -> Result<IMMDeviceEnumerator> {
    Ok(unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? })
}

fn device_id(dev: &IMMDevice) -> Result<String> {
    Ok(unsafe { take_pwstr(dev.GetId()?) })
}

fn friendly_name(dev: &IMMDevice) -> Result<String> {
    unsafe {
        let store = dev.OpenPropertyStore(STGM_READ)?;
        let value = store.GetValue(&PKEY_Device_FriendlyName)?;
        Ok(take_pwstr(PropVariantToStringAlloc(&value)?))
    }
}

fn endpoint_volume(dev: &IMMDevice) -> Result<IAudioEndpointVolume> {
    Ok(unsafe { dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)? })
}

fn default_output() -> Result<IAudioEndpointVolume> {
    endpoint_volume(&unsafe { enumerator()?.GetDefaultAudioEndpoint(eRender, eConsole)? })
}

fn default_mic() -> Result<IAudioEndpointVolume> {
    endpoint_volume(&unsafe { enumerator()?.GetDefaultAudioEndpoint(eCapture, eConsole)? })
}

fn output_devices() -> Result<Vec<IMMDevice>> {
    unsafe {
        let coll = enumerator()?.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        (0..coll.GetCount()?).map(|i| Ok(coll.Item(i)?)).collect()
    }
}

/// "C:\...\spotify.exe" -> "Spotify"
fn process_name(pid: u32) -> Option<String> {
    let path = unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(h);
        r.ok()?;
        String::from_utf16_lossy(&buf[..len as usize])
    };
    let stem = std::path::Path::new(&path).file_stem()?.to_string_lossy().to_string();
    Some(match stem.to_lowercase().as_str() {
        "msedge" => "Microsoft Edge".into(),
        "msedgewebview2" => "Edge WebView".into(),
        _ => {
            let mut c = stem.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or(stem)
        }
    })
}

/// One audio session, plus the controls to change it.
struct Session {
    pid: u32,
    system: bool,
    display_name: String,
    volume: ISimpleAudioVolume,
}

fn sessions(dev: &IMMDevice) -> Result<Vec<Session>> {
    let mut out = Vec::new();
    unsafe {
        let mgr = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)?;
        let en = mgr.GetSessionEnumerator()?;
        for i in 0..en.GetCount()? {
            let Ok(ctl) = en.GetSession(i) else { continue };
            if ctl.GetState().map(|s| s == AudioSessionStateExpired).unwrap_or(true) {
                continue;
            }
            let Ok(ctl2) = ctl.cast::<IAudioSessionControl2>() else { continue };
            let Ok(volume) = ctl.cast::<ISimpleAudioVolume>() else { continue };
            out.push(Session {
                pid: ctl2.GetProcessId().unwrap_or(0),
                system: ctl2.IsSystemSoundsSession() == S_OK,
                display_name: ctl.GetDisplayName().map(|p| take_pwstr(p)).unwrap_or_default(),
                volume,
            });
        }
    }
    Ok(out)
}

fn read_sync() -> Result<AudioState> {
    let en = enumerator()?;
    let default_sink = unsafe { en.GetDefaultAudioEndpoint(eRender, eConsole) }
        .ok()
        .and_then(|d| device_id(&d).ok())
        .unwrap_or_default();
    let mut sinks = Vec::new();
    let mut apps: Vec<AppStream> = Vec::new();
    for (i, dev) in output_devices()?.iter().enumerate() {
        let i = i as u32;
        let name = device_id(dev)?;
        let (volume, muted) = endpoint_volume(dev)
            .and_then(|v| unsafe { Ok((pct(v.GetMasterVolumeLevelScalar()?), v.GetMute()?.as_bool())) })
            .unwrap_or((0, false));
        sinks.push(Sink { index: i, description: friendly_name(dev).unwrap_or_else(|_| name.clone()), name, volume, muted });
        for s in sessions(dev).unwrap_or_default() {
            // A process gets one fader even if it plays on several devices; changes apply to all of them.
            if apps.iter().any(|a| a.index == s.pid) {
                continue;
            }
            let (volume, muted) = unsafe {
                (s.volume.GetMasterVolume().map(pct).unwrap_or(0), s.volume.GetMute().map(|b| b.as_bool()).unwrap_or(false))
            };
            let name = if s.system {
                "System sounds".to_string()
            } else if !s.display_name.is_empty() && !s.display_name.starts_with('@') {
                s.display_name
            } else {
                process_name(s.pid).unwrap_or_else(|| format!("Process {}", s.pid))
            };
            apps.push(AppStream { index: s.pid, name, sink: i, volume, muted, ..Default::default() });
        }
    }
    apps.sort_by_key(|a| a.name.to_lowercase());
    let cur = sinks.iter().find(|s| s.name == default_sink).or(sinks.first());
    let mic_muted = default_mic().and_then(|m| Ok(unsafe { m.GetMute()? }.as_bool())).unwrap_or(false);
    Ok(AudioState {
        volume: cur.map(|s| s.volume).unwrap_or(0),
        muted: cur.map(|s| s.muted).unwrap_or(false),
        default_sink,
        sinks,
        apps,
        mic_muted,
        app_max: MAX_VOLUME,
    })
}

pub async fn read_state() -> Result<AudioState> {
    blocking(read_sync).await
}

pub async fn set_volume(value: u32) -> Result<()> {
    let level = value.min(MAX_VOLUME) as f32 / 100.0;
    blocking(move || {
        unsafe { default_output()?.SetMasterVolumeLevelScalar(level, std::ptr::null())? };
        Ok(())
    })
    .await
}

pub async fn set_mute(mute: Option<bool>) -> Result<()> {
    blocking(move || unsafe {
        let v = default_output()?;
        let mute = match mute {
            Some(m) => m,
            None => !v.GetMute()?.as_bool(),
        };
        Ok(v.SetMute(mute, std::ptr::null())?)
    })
    .await
}

pub async fn toggle_mic() -> Result<()> {
    blocking(|| unsafe {
        let v = default_mic()?;
        Ok(v.SetMute(!v.GetMute()?.as_bool(), std::ptr::null())?)
    })
    .await
}

pub async fn set_default_sink(name: &str) -> Result<()> {
    let id = HSTRING::from(name);
    blocking(move || unsafe {
        let cfg: IPolicyConfig = CoCreateInstance(&CLSID_POLICY_CONFIG, None, CLSCTX_ALL)?;
        for role in [eConsole, eMultimedia, eCommunications] {
            policy::set_default_endpoint(&cfg, PCWSTR(id.as_ptr()), role).ok()?;
        }
        // Apps that follow the default device move over by themselves.
        Ok(())
    })
    .await
}

/// Apply `f` to every session of process `pid`, on every output device.
fn for_app(pid: u32, f: impl Fn(&ISimpleAudioVolume) -> windows::core::Result<()>) -> Result<()> {
    let mut found = false;
    for dev in output_devices()? {
        for s in sessions(&dev).unwrap_or_default() {
            if s.pid == pid {
                f(&s.volume)?;
                found = true;
            }
        }
    }
    if found { Ok(()) } else { Err(anyhow!("that app is no longer playing sound")) }
}

pub async fn set_app_volume(index: u32, value: u32) -> Result<()> {
    let level = value.min(MAX_VOLUME) as f32 / 100.0;
    blocking(move || for_app(index, |v| unsafe { v.SetMasterVolume(level, std::ptr::null()) })).await
}

pub async fn set_app_mute(index: u32, mute: bool) -> Result<()> {
    blocking(move || for_app(index, |v| unsafe { v.SetMute(mute, std::ptr::null()) })).await
}

/// Polls for changes. `on_change` only broadcasts when the state differs, so this is cheap.
pub async fn watch<F, Fut>(on_change: F)
where
    F: Fn() -> Fut,
    Fut: std::future::Future<Output = ()>,
{
    loop {
        on_change().await;
        tokio::time::sleep(Duration::from_millis(800)).await;
    }
}
