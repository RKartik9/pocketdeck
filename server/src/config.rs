use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default = "default_bind")]
    pub bind: String,
    pub token: String,
    /// Argon2 hash of the login password (None = password login disabled).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password_hash: Option<String>,
    /// Let the paired phone see the screen. Off unless turned on (`pocketdeck screen on`).
    #[serde(default)]
    pub screen: bool,
}

fn default_port() -> u16 {
    7878
}
fn default_bind() -> String {
    "0.0.0.0".into()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Action {
    /// Run through `sh -c`.
    Shell { cmd: String },
    /// URL, file or app passed to xdg-open.
    Open { target: String },
    /// Key combo such as "ctrl+alt+t".
    Hotkey { keys: String },
    /// Built-in action: media_play_pause, media_next, media_previous,
    /// volume_up, volume_down, volume_mute, mic_mute, lock.
    Builtin { name: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DeckButton {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default = "default_color")]
    pub color: String,
    pub action: Action,
}

fn default_color() -> String {
    "#e4e4e7".into()
}

pub fn config_dir() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("pocketdeck");
    // This project used to be called deckctl: move its settings over once.
    let old = base.join("deckctl");
    if !dir.exists() && old.is_dir() {
        let _ = fs::rename(&old, &dir);
    }
    dir
}

pub fn new_token() -> Result<String> {
    let mut buf = [0u8; 24];
    getrandom::fill(&mut buf).map_err(|e| anyhow::anyhow!("no random source: {e}"))?;
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}

/// Write atomically, readable only by this user. (On Windows the folder under %APPDATA% is already private.)
fn write_private(path: &PathBuf, contents: &str) -> Result<()> {
    use std::io::Write;
    let tmp = path.with_extension("tmp");
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
    let mut f = opts.open(&tmp)?;
    f.write_all(contents.as_bytes())?;
    f.sync_all()?;
    fs::rename(&tmp, path)?;
    Ok(())
}

impl Config {
    pub fn path() -> PathBuf {
        config_dir().join("config.toml")
    }

    pub fn load_or_create() -> Result<Self> {
        let dir = config_dir();
        fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
        let path = Self::path();
        if path.exists() {
            let raw = fs::read_to_string(&path)?;
            let cfg: Config = toml::from_str(&raw).with_context(|| format!("parsing {}", path.display()))?;
            if cfg.token.len() >= 16 {
                return Ok(cfg);
            }
        }
        let cfg = Config { port: default_port(), bind: default_bind(), token: new_token()?, password_hash: None, screen: false };
        cfg.save()?;
        Ok(cfg)
    }

    pub fn save(&self) -> Result<()> {
        write_private(&Self::path(), &toml::to_string_pretty(self)?)
    }

    /// Re-read the file, apply `f`, save. Keeps changes made by the CLI while the server runs.
    pub fn update(f: impl FnOnce(&mut Config) -> Result<()>) -> Result<Config> {
        let mut cfg = Self::load_or_create()?;
        f(&mut cfg)?;
        cfg.save()?;
        Ok(cfg)
    }
}

pub const MIN_PASSWORD_LEN: usize = 6;

pub fn hash_password(pw: &str) -> Result<String> {
    use argon2::{Argon2, PasswordHasher};
    anyhow::ensure!(pw.chars().count() >= MIN_PASSWORD_LEN, "password must be at least {MIN_PASSWORD_LEN} characters");
    anyhow::ensure!(pw.len() <= 256, "password is too long");
    let h = Argon2::default().hash_password(pw.as_bytes()).map_err(|e| anyhow::anyhow!("hashing failed: {e}"))?;
    Ok(h.to_string())
}

pub fn verify_password(pw: &str, hash: &str) -> bool {
    use argon2::{Argon2, PasswordVerifier};
    pw.len() <= 256 && Argon2::default().verify_password(pw.as_bytes(), hash).is_ok()
}

pub fn buttons_path() -> PathBuf {
    config_dir().join("buttons.json")
}

pub fn load_buttons() -> Vec<DeckButton> {
    match fs::read_to_string(buttons_path()) {
        Ok(raw) => match serde_json::from_str::<Vec<DeckButton>>(&raw) {
            Ok(mut v) => {
                if migrate(&mut v) {
                    let _ = save_buttons(&v);
                }
                v
            }
            Err(e) => {
                tracing::warn!("buttons.json is invalid ({e}); using defaults");
                default_buttons()
            }
        },
        Err(_) => default_buttons(),
    }
}

pub fn save_buttons(buttons: &[DeckButton]) -> Result<()> {
    write_private(&buttons_path(), &serde_json::to_string_pretty(buttons)?)
}

fn b(id: &str, label: &str, icon: &str, color: &str, action: Action) -> DeckButton {
    DeckButton { id: id.into(), label: label.into(), icon: icon.into(), color: color.into(), action }
}

pub fn default_buttons() -> Vec<DeckButton> {
    use Action::*;
    const LIME: &str = "#d6ff4a";
    const BLUE: &str = "#7c9cff";
    const SKY: &str = "#5ac8fa";
    const GREEN: &str = "#4ade80";
    const RED: &str = "#ff5c5c";
    const ORANGE: &str = "#ff8a4c";
    const VIOLET: &str = "#a78bfa";
    const AMBER: &str = "#ffc53d";
    const GREY: &str = "#e4e4e7";
    let home = dirs::home_dir().map(|p| p.display().to_string()).unwrap_or_else(|| "/".into());
    vec![
        b("play", "Play / Pause", "play", LIME, Builtin { name: "media_play_pause".into() }),
        b("prev", "Previous", "skip-back", BLUE, Builtin { name: "media_previous".into() }),
        b("next", "Next", "skip-forward", BLUE, Builtin { name: "media_next".into() }),
        b("mute", "Mute", "volume-x", RED, Builtin { name: "volume_mute".into() }),
        b("vdown", "Volume down", "volume-1", GREEN, Builtin { name: "volume_down".into() }),
        b("vup", "Volume up", "volume-2", GREEN, Builtin { name: "volume_up".into() }),
        b("mic", "Mic mute", "mic-off", ORANGE, Builtin { name: "mic_mute".into() }),
        #[cfg(unix)]
        b("term", "Terminal", "terminal", GREY, Hotkey { keys: "ctrl+alt+t".into() }),
        #[cfg(windows)]
        b("term", "Terminal", "terminal", GREY, Shell { cmd: "wt".into() }),
        #[cfg(unix)]
        b("web", "Brave", "globe", ORANGE, Shell { cmd: "brave".into() }),
        #[cfg(unix)]
        b("yt", "YouTube", "tv", RED, Shell { cmd: "brave https://www.youtube.com".into() }),
        #[cfg(windows)]
        b("web", "Brave", "globe", ORANGE, Shell { cmd: "start brave".into() }),
        #[cfg(windows)]
        b("yt", "YouTube", "tv", RED, Shell { cmd: "start brave https://www.youtube.com".into() }),
        #[cfg(unix)]
        b("shot", "Screenshot", "camera", VIOLET, Hotkey { keys: "print".into() }),
        #[cfg(windows)]
        b("shot", "Screenshot", "camera", VIOLET, Hotkey { keys: "super+shift+s".into() }),
        b("files", "Files", "folder", AMBER, Open { target: home }),
        b("lock", "Lock", "lock", SKY, Builtin { name: "lock".into() }),
    ]
}

/// Convert keys saved by the first version (emoji icons, saturated colours) to the current style.
/// Returns true if anything changed.
fn migrate(buttons: &mut [DeckButton]) -> bool {
    let icon = |e: &str| -> Option<&'static str> {
        Some(match e.trim_end_matches('\u{fe0f}') {
            "⏯" => "play", "⏮" => "skip-back", "⏭" => "skip-forward", "🔇" => "volume-x", "🔉" => "volume-1",
            "🔊" => "volume-2", "🎙" => "mic-off", "💻" => "terminal", "🌐" | "🦁" => "globe", "▶" => "tv",
            "📸" => "camera", "📁" => "folder", "🔒" => "lock", "⭐" => "star",
            _ => return None,
        })
    };
    let color = |c: &str| -> Option<&'static str> {
        Some(match c.to_ascii_lowercase().as_str() {
            "#3b5bdb" | "#364fc7" => "#7c9cff", "#1971c2" | "#0c8599" => "#5ac8fa", "#2b8a3e" | "#5c940d" => "#4ade80",
            "#c92a2a" => "#ff5c5c", "#a61e4d" => "#ff7ab6", "#e8590c" => "#ff8a4c", "#e67700" => "#ffc53d",
            "#5f3dc4" | "#862e9c" => "#a78bfa", "#212529" | "#495057" | "#2a2f3a" => "#e4e4e7",
            _ => return None,
        })
    };
    let mut changed = false;
    for b in buttons {
        if let Some(i) = icon(&b.icon) { b.icon = i.into(); changed = true; }
        if let Some(c) = color(&b.color) { b.color = c.into(); changed = true; }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_roundtrip() {
        let h = hash_password("correct horse").unwrap();
        assert!(h.starts_with("$argon2"));
        assert!(verify_password("correct horse", &h));
        assert!(!verify_password("wrong horse", &h));
        assert!(hash_password("short").is_err());
    }

    #[test]
    fn migrates_old_keys() {
        let mut v = vec![
            b("x", "X", "⏯️", "#3b5bdb", Action::Builtin { name: "media_play_pause".into() }),
            b("y", "Y", "🚀", "#123456", Action::Builtin { name: "lock".into() }),
        ];
        assert!(migrate(&mut v));
        assert_eq!((v[0].icon.as_str(), v[0].color.as_str()), ("play", "#7c9cff"));
        assert_eq!((v[1].icon.as_str(), v[1].color.as_str()), ("🚀", "#123456"));
        assert!(!migrate(&mut v));
    }
}
