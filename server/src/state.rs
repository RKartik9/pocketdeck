use crate::config::{Config, DeckButton};
use crate::modules::{audio::AudioState, input::Input, media::MediaState, stats::Stats, system::Brightness};
use serde::Serialize;
use std::sync::Arc;
use tokio::sync::{Notify, RwLock, broadcast};
use crate::platform::Session as Connection;

/// Messages pushed from the server to every phone.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMsg {
    Hello { hostname: String, version: String, screen: bool },
    Audio(AudioState),
    Media(MediaState),
    Stats(Stats),
    Brightness { brightness: Option<Brightness> },
    Buttons { buttons: Vec<DeckButton> },
    Error { message: String },
    /// Sent to a phone just before it is disconnected because another device took over.
    Kicked,
}

pub struct AppState {
    pub cfg: RwLock<Config>,
    pub tx: broadcast::Sender<Arc<str>>,
    pub audio: RwLock<Option<AudioState>>,
    pub media: RwLock<MediaState>,
    pub preferred_player: RwLock<Option<String>>,
    pub media_poke: Notify,
    pub stats: RwLock<Option<Stats>>,
    pub brightness: RwLock<Option<Brightness>>,
    pub buttons: RwLock<Vec<DeckButton>>,
    pub session: Option<Connection>,
    pub input: Input,
    pub limiter: crate::login::Limiter,
    /// Bumped whenever the token changes; open sockets close themselves.
    pub token_epoch: tokio::sync::watch::Sender<u64>,
    /// Id of the one connection allowed to control the PC. A new connection takes over.
    pub owner: tokio::sync::watch::Sender<u64>,
    pub next_conn_id: std::sync::atomic::AtomicU64,
}

pub type Shared = Arc<AppState>;

impl AppState {
    pub fn broadcast(&self, msg: &ServerMsg) {
        if let Ok(s) = serde_json::to_string(msg) {
            let _ = self.tx.send(s.into());
        }
    }

    /// Store a new config (after the token changed) and disconnect every open socket.
    pub async fn replace_config(&self, cfg: crate::config::Config) {
        *self.cfg.write().await = cfg;
        self.token_epoch.send_modify(|e| *e += 1);
    }

    pub fn has_clients(&self) -> bool {
        self.tx.receiver_count() > 0
    }

    pub fn session(&self) -> anyhow::Result<&Connection> {
        self.session.as_ref().ok_or_else(|| anyhow::anyhow!("media and lock controls are unavailable (no D-Bus session bus)"))
    }

    pub async fn refresh_audio(&self) {
        match crate::modules::audio::read_state().await {
            Ok(a) => {
                let mut cur = self.audio.write().await;
                if cur.as_ref() != Some(&a) {
                    *cur = Some(a.clone());
                    drop(cur);
                    self.broadcast(&ServerMsg::Audio(a));
                }
            }
            Err(e) => tracing::warn!("audio: {e}"),
        }
    }

    pub async fn refresh_media(&self) {
        let Some(conn) = &self.session else { return };
        let pref = self.preferred_player.read().await.clone();
        match crate::modules::media::read_state(conn, pref.as_deref()).await {
            Ok(m) => {
                let mut cur = self.media.write().await;
                if *cur != m {
                    *cur = m.clone();
                    drop(cur);
                    self.broadcast(&ServerMsg::Media(m));
                }
            }
            Err(e) => tracing::debug!("media: {e}"),
        }
    }

    pub async fn refresh_brightness(&self) {
        let b = crate::modules::system::get_brightness().await;
        *self.brightness.write().await = b.clone();
        self.broadcast(&ServerMsg::Brightness { brightness: b });
    }
}
