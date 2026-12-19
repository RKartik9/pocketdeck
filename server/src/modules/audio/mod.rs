//! Volume, mute, output device and per-app volume.
//! Linux: PulseAudio / PipeWire-pulse through `pactl`. Windows: Core Audio.
use serde::Serialize;

#[cfg(unix)]
mod linux;
#[cfg(unix)]
pub use linux::*;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::*;

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct Sink {
    pub index: u32,
    /// Stable id used to select the device (pactl sink name, or Windows endpoint id).
    pub name: String,
    pub description: String,
    pub volume: u32,
    pub muted: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct AppStream {
    /// pactl sink-input index, or process id on Windows.
    pub index: u32,
    pub name: String,
    pub media: String,
    pub icon: String,
    pub sink: u32,
    pub volume: u32,
    pub muted: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct AudioState {
    pub default_sink: String,
    pub volume: u32,
    pub muted: bool,
    pub sinks: Vec<Sink>,
    pub apps: Vec<AppStream>,
    pub mic_muted: bool,
    /// Highest per-app volume the platform allows (150 with PulseAudio, 100 on Windows).
    pub app_max: u32,
}

pub async fn change_volume(delta: i32) -> anyhow::Result<()> {
    let st = read_state().await?;
    let v = (st.volume as i32 + delta).clamp(0, 100) as u32;
    set_volume(v).await
}
