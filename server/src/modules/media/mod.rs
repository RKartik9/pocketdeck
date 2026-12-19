//! Now playing and transport controls.
//! Linux: MPRIS over the D-Bus session bus. Windows: the system media transport controls.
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
pub struct PlayerInfo {
    /// D-Bus name (org.mpris.MediaPlayer2.spotify) on Linux, app id (Spotify.exe) on Windows.
    pub id: String,
    pub name: String,
    pub status: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Remote http(s) art URL; local files are served through /api/art.
    pub art_url: String,
    #[serde(skip)]
    pub art_file: Option<String>,
    #[serde(skip)]
    pub track_id: Option<String>,
    pub length_us: i64,
    pub position_us: i64,
    pub can_go_next: bool,
    pub can_go_previous: bool,
    pub can_seek: bool,
    pub can_control: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct MediaState {
    pub players: Vec<PlayerInfo>,
    /// id of the player the controls act on
    pub active: Option<String>,
}

impl MediaState {
    pub fn active_player(&self) -> Option<&PlayerInfo> {
        let id = self.active.as_ref()?;
        self.players.iter().find(|p| &p.id == id)
    }
}

/// Pick the player the controls act on, and point local cover art at /api/art.
pub(crate) fn finish(mut players: Vec<PlayerInfo>, preferred: Option<&str>) -> MediaState {
    let active = preferred
        .filter(|id| players.iter().any(|p| p.id == *id))
        .map(str::to_string)
        .or_else(|| players.iter().find(|p| p.status == "Playing").map(|p| p.id.clone()))
        .or_else(|| players.iter().find(|p| p.status == "Paused").map(|p| p.id.clone()))
        .or_else(|| players.first().map(|p| p.id.clone()));
    // Local art files get a URL with a cache-busting key; the server only serves the advertised file.
    for p in &mut players {
        if let Some(f) = &p.art_file {
            p.art_url = format!("/api/art?p={}&k={}", urlencoding::encode(&p.id), urlencoding::encode(f));
        }
    }
    MediaState { players, active }
}
