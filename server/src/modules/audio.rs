//! PulseAudio / PipeWire-pulse control through `pactl`.
use anyhow::{Result, bail};
use serde::Serialize;
use std::time::Duration;
use tokio::{io::AsyncBufReadExt, process::Command};

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct Sink {
    pub index: u32,
    pub name: String,
    pub description: String,
    pub volume: u32,
    pub muted: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct AppStream {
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
}

pub async fn pactl(args: &[&str]) -> Result<String> {
    let out = Command::new("pactl").env("LC_ALL", "C").args(args).output().await?;
    if !out.status.success() {
        bail!("pactl {}: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// First percentage in a `Volume:` line.
fn parse_percent(line: &str) -> Option<u32> {
    line.split('/').nth(1)?.trim().trim_end_matches('%').parse().ok()
}

fn prop(line: &str, key: &str) -> Option<String> {
    let rest = line.trim().strip_prefix(key)?.trim_start().strip_prefix('=')?.trim();
    Some(rest.trim_matches('"').to_string())
}

fn parse_sinks(raw: &str) -> Vec<Sink> {
    let mut out: Vec<Sink> = Vec::new();
    for line in raw.lines() {
        let t = line.trim();
        if let Some(n) = line.strip_prefix("Sink #") {
            out.push(Sink { index: n.trim().parse().unwrap_or(0), ..Default::default() });
            continue;
        }
        let Some(cur) = out.last_mut() else { continue };
        if let Some(v) = t.strip_prefix("Name: ") {
            cur.name = v.into();
        } else if let Some(v) = t.strip_prefix("Description: ") {
            cur.description = v.into();
        } else if let Some(v) = t.strip_prefix("Mute: ") {
            cur.muted = v == "yes";
        } else if t.starts_with("Volume: ") && line.starts_with("\tVolume") {
            cur.volume = parse_percent(t).unwrap_or(0);
        }
    }
    out
}

fn parse_inputs(raw: &str) -> Vec<AppStream> {
    let mut out: Vec<AppStream> = Vec::new();
    for line in raw.lines() {
        let t = line.trim();
        if let Some(n) = line.strip_prefix("Sink Input #") {
            out.push(AppStream { index: n.trim().parse().unwrap_or(0), ..Default::default() });
            continue;
        }
        let Some(cur) = out.last_mut() else { continue };
        if let Some(v) = t.strip_prefix("Sink: ") {
            cur.sink = v.parse().unwrap_or(0);
        } else if let Some(v) = t.strip_prefix("Mute: ") {
            cur.muted = v == "yes";
        } else if t.starts_with("Volume: ") && line.starts_with("\tVolume") {
            cur.volume = parse_percent(t).unwrap_or(0);
        } else if let Some(v) = prop(t, "application.name") {
            cur.name = v;
        } else if let Some(v) = prop(t, "media.name") {
            cur.media = v;
        } else if let Some(v) = prop(t, "application.icon_name") {
            cur.icon = v;
        } else if cur.name.is_empty()
            && let Some(v) = prop(t, "application.process.binary")
        {
            cur.name = v;
        }
    }
    out
}

pub async fn read_state() -> Result<AudioState> {
    let (sinks, inputs, default, mic) = tokio::join!(
        pactl(&["list", "sinks"]),
        pactl(&["list", "sink-inputs"]),
        pactl(&["get-default-sink"]),
        pactl(&["get-source-mute", "@DEFAULT_SOURCE@"]),
    );
    let sinks = parse_sinks(&sinks?);
    let default_sink = default.map(|s| s.trim().to_string()).unwrap_or_default();
    let cur = sinks.iter().find(|s| s.name == default_sink).or(sinks.first());
    Ok(AudioState {
        volume: cur.map(|s| s.volume).unwrap_or(0),
        muted: cur.map(|s| s.muted).unwrap_or(false),
        default_sink,
        apps: parse_inputs(&inputs.unwrap_or_default()),
        mic_muted: mic.map(|s| s.contains("yes")).unwrap_or(false),
        sinks,
    })
}

const MAX_VOLUME: u32 = 150;

pub async fn set_volume(value: u32) -> Result<()> {
    pactl(&["set-sink-volume", "@DEFAULT_SINK@", &format!("{}%", value.min(MAX_VOLUME))]).await.map(drop)
}

pub async fn change_volume(delta: i32) -> Result<()> {
    let st = read_state().await?;
    let v = (st.volume as i32 + delta).clamp(0, 100) as u32;
    set_volume(v).await
}

pub async fn set_mute(mute: Option<bool>) -> Result<()> {
    let arg = match mute { Some(true) => "1", Some(false) => "0", None => "toggle" };
    pactl(&["set-sink-mute", "@DEFAULT_SINK@", arg]).await.map(drop)
}

pub async fn toggle_mic() -> Result<()> {
    pactl(&["set-source-mute", "@DEFAULT_SOURCE@", "toggle"]).await.map(drop)
}

pub async fn set_default_sink(name: &str) -> Result<()> {
    pactl(&["set-default-sink", name]).await?;
    // Move playing streams to the new sink too.
    let inputs = parse_inputs(&pactl(&["list", "sink-inputs"]).await?);
    for i in inputs {
        let _ = pactl(&["move-sink-input", &i.index.to_string(), name]).await;
    }
    Ok(())
}

pub async fn set_app_volume(index: u32, value: u32) -> Result<()> {
    pactl(&["set-sink-input-volume", &index.to_string(), &format!("{}%", value.min(MAX_VOLUME))]).await.map(drop)
}

pub async fn set_app_mute(index: u32, mute: bool) -> Result<()> {
    pactl(&["set-sink-input-mute", &index.to_string(), if mute { "1" } else { "0" }]).await.map(drop)
}

/// Runs `pactl subscribe` and calls `on_change` (debounced) when anything audio-related changes.
pub async fn watch<F, Fut>(on_change: F)
where
    F: Fn() -> Fut,
    Fut: std::future::Future<Output = ()>,
{
    loop {
        let child = Command::new("pactl")
            .env("LC_ALL", "C")
            .arg("subscribe")
            .stdout(std::process::Stdio::piped())
            .kill_on_drop(true)
            .spawn();
        let mut child = match child {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!("pactl subscribe failed: {e}");
                tokio::time::sleep(Duration::from_secs(10)).await;
                continue;
            }
        };
        let mut lines = tokio::io::BufReader::new(child.stdout.take().unwrap()).lines();
        on_change().await;
        loop {
            match lines.next_line().await {
                Ok(Some(l)) if l.contains("sink") || l.contains("source") || l.contains("server") => {
                    // Debounce bursts of events (dragging a slider produces many).
                    tokio::time::sleep(Duration::from_millis(120)).await;
                    while let Ok(Ok(Some(_))) =
                        tokio::time::timeout(Duration::from_millis(5), lines.next_line()).await
                    {}
                    on_change().await;
                }
                Ok(Some(_)) => {}
                _ => break,
            }
        }
        tracing::warn!("pactl subscribe exited; restarting");
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_inputs() {
        let raw = "Sink Input #42\n\tDriver: protocol-native.c\n\tSink: 1\n\tMute: no\n\tVolume: front-left: 32768 /  50% / -18.06 dB,   front-right: 32768 /  50% / -18.06 dB\n\t        balance 0.00\n\tProperties:\n\t\tmedia.name = \"Playback\"\n\t\tapplication.name = \"Firefox\"\n\t\tapplication.icon_name = \"firefox\"\n";
        let v = parse_inputs(raw);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].index, 42);
        assert_eq!(v[0].sink, 1);
        assert_eq!(v[0].volume, 50);
        assert_eq!(v[0].name, "Firefox");
        assert_eq!(v[0].media, "Playback");
    }

    #[test]
    fn parses_sinks() {
        let raw = "Sink #0\n\tState: RUNNING\n\tName: alsa_output.pci\n\tDescription: Speakers\n\tMute: yes\n\tVolume: front-left: 65536 / 100% / 0.00 dB\n\tBase Volume: 65536 / 100% / 0.00 dB\n";
        let v = parse_sinks(raw);
        assert_eq!(v[0].name, "alsa_output.pci");
        assert_eq!(v[0].volume, 100);
        assert!(v[0].muted);
    }
}
