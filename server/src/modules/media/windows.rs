//! Media control through Windows' system media transport controls: the same sessions the
//! volume flyout shows (Spotify, browsers, Media Player, VLC 4, ...).
use super::{MediaState, PlayerInfo};
use crate::platform::{Session, win::blocking};
use anyhow::{Result, anyhow, bail};
use std::{
    collections::HashMap,
    hash::{Hash, Hasher},
    path::PathBuf,
    sync::{LazyLock, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};
use windows::{
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as MediaSession,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionMediaProperties as Properties,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Storage::Streams::DataReader,
};

/// player id -> (track key, art file written for that track)
static ART: LazyLock<Mutex<HashMap<String, (String, String)>>> = LazyLock::new(Default::default);

/// Sessions with an id each. Two sessions from the same app get "#2", "#3", ...
fn sessions() -> Result<Vec<(String, MediaSession)>> {
    let mgr = Manager::RequestAsync()?.join()?;
    let list = mgr.GetSessions()?;
    let mut seen: HashMap<String, u32> = HashMap::new();
    let mut out = Vec::new();
    for i in 0..list.Size()? {
        let s = list.GetAt(i)?;
        let app = s.SourceAppUserModelId()?.to_string();
        let n = seen.entry(app.clone()).or_insert(0);
        *n += 1;
        out.push((if *n == 1 { app } else { format!("{app}#{n}") }, s));
    }
    Ok(out)
}

fn find(id: &str) -> Result<MediaSession> {
    sessions()?.into_iter().find(|(i, _)| i == id).map(|(_, s)| s).ok_or_else(|| anyhow!("that player has closed"))
}

/// "Spotify.exe", "308046B0AF4A39CB" (Firefox), "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic" -> a name.
fn app_name(id: &str) -> String {
    let lower = id.to_lowercase();
    for (needle, name) in [
        ("spotify", "Spotify"),
        ("msedge", "Microsoft Edge"),
        ("chrome", "Chrome"),
        ("firefox", "Firefox"),
        ("308046b0af4a39cb", "Firefox"),
        ("brave", "Brave"),
        ("opera", "Opera"),
        ("vlc", "VLC"),
        ("zunemusic", "Media Player"),
        ("zunevideo", "Films & TV"),
        ("discord", "Discord"),
    ] {
        if lower.contains(needle) {
            return name.into();
        }
    }
    let s = id.split(['!', '#']).next().unwrap_or(id);
    let s = s.rsplit(['\\', '/']).next().unwrap_or(s);
    let s = s.split('_').next().unwrap_or(s);
    let s = s.strip_suffix(".exe").or_else(|| s.strip_suffix(".EXE")).unwrap_or(s);
    s.rsplit('.').next().unwrap_or(s).to_string()
}

/// Now, in the 100 ns ticks since 1601 that WinRT's DateTime uses.
fn now_ticks() -> i64 {
    let since_unix = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    (since_unix.as_nanos() / 100) as i64 + 116_444_736_000_000_000
}

fn art_dir() -> PathBuf {
    dirs::cache_dir().unwrap_or_else(std::env::temp_dir).join("pocketdeck").join("art")
}

/// Write the track's thumbnail to a file once per track, so /api/art can serve it.
fn art_file(id: &str, props: &Properties, track_key: &str) -> Option<String> {
    let mut cache = ART.lock().unwrap();
    if let Some((k, path)) = cache.get(id)
        && k == track_key
    {
        return Some(path.clone());
    }
    let (bytes, ext) = match read_thumbnail(props) {
        Ok(v) => v,
        // Players often set the thumbnail a moment after the title: try again next poll.
        Err(e) => {
            tracing::debug!("no art for {id}: {e}");
            return None;
        }
    };
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (id, track_key).hash(&mut h);
    let dir = art_dir();
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join(format!("{:016x}.{ext}", h.finish())).to_string_lossy().to_string();
    std::fs::write(&path, bytes).ok()?;
    if let Some((_, old)) = cache.insert(id.to_string(), (track_key.to_string(), path.clone()))
        && old != path
    {
        let _ = std::fs::remove_file(old);
    }
    Some(path)
}

fn read_thumbnail(props: &Properties) -> Result<(Vec<u8>, &'static str)> {
    let stream = props.Thumbnail()?.OpenReadAsync()?.join()?;
    let ext = if stream.ContentType()?.to_string().contains("png") { "png" } else { "jpg" };
    let size = stream.Size()?;
    if size == 0 || size > 20 << 20 {
        bail!("thumbnail size {size}");
    }
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    let got = reader.LoadAsync(size as u32)?.join()?;
    let mut buf = vec![0u8; got as usize];
    reader.ReadBytes(&mut buf)?;
    Ok((buf, ext))
}

fn read_player(id: String, s: &MediaSession) -> Result<PlayerInfo> {
    let playback = s.GetPlaybackInfo()?;
    let status = match playback.PlaybackStatus()? {
        Status::Playing => "Playing",
        Status::Paused => "Paused",
        _ => "Stopped",
    };
    let controls = playback.Controls()?;
    let tl = s.GetTimelineProperties()?;
    let start = tl.StartTime()?.Duration;
    let length = (tl.EndTime()?.Duration - start).max(0);
    let mut pos = tl.Position()?.Duration - start;
    if status == "Playing" {
        // The position is a snapshot taken at LastUpdatedTime.
        pos += (now_ticks() - tl.LastUpdatedTime()?.UniversalTime).max(0);
    }
    if length > 0 {
        pos = pos.clamp(0, length);
    }
    let props = s.TryGetMediaPropertiesAsync()?.join()?;
    let title = props.Title()?.to_string();
    let artist = props.Artist()?.to_string();
    let album = props.AlbumTitle()?.to_string();
    let art_file = if title.is_empty() { None } else { art_file(&id, &props, &format!("{title}\n{artist}\n{album}")) };
    Ok(PlayerInfo {
        name: app_name(&id),
        status: status.into(),
        title,
        artist,
        album,
        art_file,
        length_us: length / 10,
        position_us: pos.max(0) / 10,
        can_go_next: controls.IsNextEnabled()?,
        can_go_previous: controls.IsPreviousEnabled()?,
        can_seek: controls.IsPlaybackPositionEnabled()? && length > 0,
        can_control: controls.IsPlayPauseToggleEnabled()? || controls.IsPlayEnabled()? || controls.IsPauseEnabled()?,
        id,
        ..Default::default()
    })
}

pub async fn read_state(_session: &Session, preferred: Option<&str>) -> Result<MediaState> {
    let preferred = preferred.map(str::to_string);
    blocking(move || {
        let mut players = Vec::new();
        for (id, s) in sessions()? {
            match read_player(id.clone(), &s) {
                Ok(p) => players.push(p),
                Err(e) => tracing::debug!("skip player {id}: {e}"),
            }
        }
        // Forget art for players that have gone away.
        let mut cache = ART.lock().unwrap();
        let gone: Vec<String> = cache.keys().filter(|k| !players.iter().any(|p| &p.id == *k)).cloned().collect();
        for k in gone {
            if let Some((_, path)) = cache.remove(&k) {
                let _ = std::fs::remove_file(path);
            }
        }
        drop(cache);
        Ok(super::finish(players, preferred.as_deref()))
    })
    .await
}

pub async fn command(_session: &Session, player: &str, action: &str) -> Result<()> {
    let (player, action) = (player.to_string(), action.to_string());
    blocking(move || {
        let s = find(&player)?;
        let op = match action.as_str() {
            "play_pause" => s.TryTogglePlayPauseAsync()?,
            "play" => s.TryPlayAsync()?,
            "pause" => s.TryPauseAsync()?,
            "stop" => s.TryStopAsync()?,
            "next" => s.TrySkipNextAsync()?,
            "previous" => s.TrySkipPreviousAsync()?,
            other => bail!("unknown media action {other}"),
        };
        if !op.join()? {
            bail!("the player ignored {action}");
        }
        Ok(())
    })
    .await
}

/// Seek to an absolute position (microseconds).
pub async fn set_position(_session: &Session, player: &PlayerInfo, position_us: i64) -> Result<()> {
    let id = player.id.clone();
    blocking(move || {
        let s = find(&id)?;
        let start = s.GetTimelineProperties()?.StartTime()?.Duration;
        if !s.TryChangePlaybackPositionAsync(start + position_us.max(0) * 10)?.join()? {
            bail!("the player can't seek");
        }
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    #[test]
    fn app_names() {
        assert_eq!(super::app_name("Spotify.exe"), "Spotify");
        assert_eq!(super::app_name("308046B0AF4A39CB"), "Firefox");
        assert_eq!(super::app_name("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"), "Media Player");
        assert_eq!(super::app_name("C:\\Apps\\foobar2000.exe"), "foobar2000");
    }
}
