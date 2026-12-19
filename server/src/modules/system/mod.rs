//! Lock, sleep, restart, shut down, and display brightness.
use serde::Serialize;

#[cfg(unix)]
mod linux;
#[cfg(unix)]
pub use linux::*;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::*;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Brightness {
    /// 0..=100
    pub value: u32,
    /// Linux: "backlight", "ddc" or "xrandr" (software dimming). Windows: "wmi" (laptop panel) or "ddc".
    pub method: String,
}
