//! Deck button actions and built-ins.
use crate::config::Action;
use crate::modules::{audio, input::{InputCmd, parse_combo}, media, system};
use crate::state::AppState;
use anyhow::{Result, anyhow, bail};
use std::process::Stdio;
use tokio::process::Command;

/// Start a program detached from the server (own process group, no stdio).
pub fn spawn_detached(program: &str, args: &[&str]) -> Result<()> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map_err(|e| anyhow!("{program}: {e}"))?;
    tokio::spawn(async move {
        let _ = child.wait().await;
    });
    Ok(())
}

pub async fn media_action(st: &AppState, action: &str) -> Result<()> {
    let conn = st.session()?;
    if st.media.read().await.active.is_none() {
        // First command after startup can arrive before the first poll.
        st.refresh_media().await;
    }
    let player = st.media.read().await.active.clone().ok_or_else(|| anyhow!("no media player is running"))?;
    media::command(conn, &player, action).await?;
    st.media_poke.notify_one();
    Ok(())
}

pub async fn builtin(st: &AppState, name: &str) -> Result<()> {
    match name {
        "media_play_pause" => media_action(st, "play_pause").await,
        "media_next" => media_action(st, "next").await,
        "media_previous" => media_action(st, "previous").await,
        "volume_up" => audio::change_volume(5).await,
        "volume_down" => audio::change_volume(-5).await,
        "volume_mute" => audio::set_mute(None).await,
        "mic_mute" => audio::toggle_mic().await,
        "lock" => system::lock(st.session()?).await,
        other => bail!("unknown built-in action {other}"),
    }
}

pub async fn run(st: &AppState, action: &Action) -> Result<()> {
    match action {
        Action::Shell { cmd } => spawn_detached("sh", &["-c", cmd]),
        Action::Open { target } => spawn_detached("xdg-open", &[&expand_home(target)]),
        Action::Hotkey { keys } => {
            st.input.send(InputCmd::Combo(parse_combo(keys)?));
            Ok(())
        }
        Action::Builtin { name } => builtin(st, name).await,
    }
}

/// "~/x" -> "/home/me/x" (xdg-open does not expand ~).
fn expand_home(path: &str) -> String {
    match (path.strip_prefix('~'), dirs::home_dir()) {
        (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with('/') => format!("{}{rest}", home.display()),
        _ => path.to_string(),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn expands_home() {
        let home = dirs::home_dir().unwrap().display().to_string();
        assert_eq!(super::expand_home("~/Downloads"), format!("{home}/Downloads"));
        assert_eq!(super::expand_home("~"), home);
        assert_eq!(super::expand_home("https://x.y/~a"), "https://x.y/~a");
        assert_eq!(super::expand_home("~other/x"), "~other/x");
    }
}
