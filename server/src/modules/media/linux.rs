//! Media control over MPRIS (D-Bus session bus). Works with Spotify, VLC,
//! Firefox, Chrome/Chromium (YouTube, etc.), and any other MPRIS player.
use super::{MediaState, PlayerInfo};
use anyhow::{Result, anyhow};
use std::collections::HashMap;
use zbus::{
    Connection,
    zvariant::{ObjectPath, OwnedValue, Value},
};

const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER_IFACE: &str = "org.mpris.MediaPlayer2.Player";

fn as_string(v: &Value) -> String {
    match v {
        Value::Str(s) => s.to_string(),
        Value::ObjectPath(p) => p.to_string(),
        Value::Value(b) => as_string(b),
        Value::Array(a) => a.inner().iter().map(as_string).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", "),
        _ => String::new(),
    }
}

fn as_i64(v: &Value) -> i64 {
    match v {
        Value::I64(n) => *n,
        Value::U64(n) => *n as i64,
        Value::I32(n) => *n as i64,
        Value::U32(n) => *n as i64,
        Value::F64(n) => *n as i64,
        Value::Value(b) => as_i64(b),
        _ => 0,
    }
}

fn as_bool(v: Option<&OwnedValue>) -> bool {
    matches!(v.map(|v| &**v), Some(Value::Bool(true)))
}

async fn get_all(conn: &Connection, dest: &str, iface: &str) -> Result<HashMap<String, OwnedValue>> {
    let msg = conn
        .call_method(Some(dest), PATH, Some("org.freedesktop.DBus.Properties"), "GetAll", &(iface,))
        .await?;
    Ok(msg.body().deserialize::<HashMap<String, OwnedValue>>()?)
}

async fn list_player_names(conn: &Connection) -> Result<Vec<String>> {
    let msg = conn
        .call_method(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", Some("org.freedesktop.DBus"), "ListNames", &())
        .await?;
    let mut names: Vec<String> = msg.body().deserialize::<Vec<String>>()?.into_iter().filter(|n| n.starts_with(PREFIX)).collect();
    names.sort();
    Ok(names)
}

async fn read_player(conn: &Connection, id: &str) -> Result<PlayerInfo> {
    let p = get_all(conn, id, PLAYER_IFACE).await?;
    let root = get_all(conn, id, "org.mpris.MediaPlayer2").await.unwrap_or_default();
    let mut info = PlayerInfo {
        id: id.to_string(),
        name: root.get("Identity").map(|v| as_string(v)).filter(|s| !s.is_empty())
            .unwrap_or_else(|| id.trim_start_matches(PREFIX).split('.').next().unwrap_or(id).to_string()),
        status: p.get("PlaybackStatus").map(|v| as_string(v)).unwrap_or_else(|| "Stopped".into()),
        position_us: p.get("Position").map(|v| as_i64(v)).unwrap_or(0),
        can_go_next: as_bool(p.get("CanGoNext")),
        can_go_previous: as_bool(p.get("CanGoPrevious")),
        can_seek: as_bool(p.get("CanSeek")),
        can_control: as_bool(p.get("CanControl")),
        ..Default::default()
    };
    if let Some(meta) = p.get("Metadata")
        && let Value::Dict(d) = &**meta
    {
        let meta: HashMap<String, &Value> = d.iter().map(|(k, v)| (as_string(k), v)).collect();
        let g = |k: &str| meta.get(k).map(|v| as_string(v)).unwrap_or_default();
        info.title = g("xesam:title");
        info.artist = g("xesam:artist");
        info.album = g("xesam:album");
        info.length_us = meta.get("mpris:length").map(|v| as_i64(v)).unwrap_or(0);
        let tid = g("mpris:trackid");
        info.track_id = (!tid.is_empty()).then_some(tid);
        let art = g("mpris:artUrl");
        if let Some(path) = art.strip_prefix("file://") {
            let path = urlencoding::decode(path).map(|c| c.into_owned()).unwrap_or_else(|_| path.to_string());
            info.art_file = Some(path);
        } else if art.starts_with("http://") || art.starts_with("https://") || art.starts_with("data:image/") {
            info.art_url = art;
        }
    }
    Ok(info)
}

pub async fn read_state(conn: &Connection, preferred: Option<&str>) -> Result<MediaState> {
    let mut players = Vec::new();
    for id in list_player_names(conn).await? {
        match read_player(conn, &id).await {
            Ok(p) => players.push(p),
            Err(e) => tracing::debug!("skip player {id}: {e}"),
        }
    }
    Ok(super::finish(players, preferred))
}

pub async fn command(conn: &Connection, player: &str, action: &str) -> Result<()> {
    let method = match action {
        "play_pause" => "PlayPause",
        "play" => "Play",
        "pause" => "Pause",
        "stop" => "Stop",
        "next" => "Next",
        "previous" => "Previous",
        other => return Err(anyhow!("unknown media action {other}")),
    };
    conn.call_method(Some(player), PATH, Some(PLAYER_IFACE), method, &()).await?;
    Ok(())
}

/// Seek to an absolute position (microseconds).
pub async fn set_position(conn: &Connection, player: &PlayerInfo, position_us: i64) -> Result<()> {
    let position_us = position_us.max(0);
    if let Some(tid) = &player.track_id
        && let Ok(path) = ObjectPath::try_from(tid.as_str())
        && conn
            .call_method(Some(player.id.as_str()), PATH, Some(PLAYER_IFACE), "SetPosition", &(path, position_us))
            .await
            .is_ok()
    {
        return Ok(());
    }
    // Fallback: relative seek.
    let offset = position_us - player.position_us;
    conn.call_method(Some(player.id.as_str()), PATH, Some(PLAYER_IFACE), "Seek", &(offset,)).await?;
    Ok(())
}
