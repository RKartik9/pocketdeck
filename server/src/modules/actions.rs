//! Deck button actions and built-ins.
use crate::config::Action;
use crate::modules::{audio, input::{InputCmd, parse_combo}, media, system};
use crate::state::AppState;
use anyhow::{Result, anyhow, bail};
use std::process::Stdio;
use tokio::process::Command;

/// Start a program detached from the server (own process group, no stdio).
pub fn spawn_detached(cmd: &mut Command, what: &str) -> Result<()> {
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(unix)]
    cmd.process_group(0);
    #[cfg(windows)]
    cmd.creation_flags(crate::platform::win::CREATE_NEW_PROCESS_GROUP | crate::platform::win::CREATE_NO_WINDOW);
    let mut child = cmd.spawn().map_err(|e| anyhow!("{what}: {e}"))?;
    tokio::spawn(async move {
        let _ = child.wait().await;
    });
    Ok(())
}

/// Run a command line through the system shell (`sh -c`, or `cmd /C` on Windows).
fn shell(line: &str) -> Result<()> {
    #[cfg(unix)]
    {
        spawn_detached(Command::new("sh").args(["-c", line]), "sh")
    }
    #[cfg(windows)]
    {
        // raw_arg: cmd.exe has its own quoting rules, so pass the line exactly as typed.
        spawn_detached(Command::new("cmd").raw_arg(format!("/D /S /C \"{line}\"")), "cmd")
    }
}

/// Open a URL, file or folder with its default app.
async fn open(target: &str) -> Result<()> {
    let target = expand_home(target);
    #[cfg(unix)]
    {
        spawn_detached(Command::new("xdg-open").arg(&target), "xdg-open")
    }
    #[cfg(windows)]
    {
        use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        use windows::core::{HSTRING, w};
        tokio::task::spawn_blocking(move || {
            let file = HSTRING::from(target.as_str());
            // Values above 32 mean success.
            let r = unsafe { ShellExecuteW(None, w!("open"), &file, None, None, SW_SHOWNORMAL) };
            if r.0 as isize <= 32 {
                anyhow::bail!("couldn't open {target}");
            }
            Ok(())
        })
        .await?
    }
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
        Action::Shell { cmd } => shell(cmd),
        Action::Open { target } => open(target).await,
        Action::Hotkey { keys } => {
            st.input.send(InputCmd::Combo(parse_combo(keys)?));
            Ok(())
        }
        Action::Builtin { name } => builtin(st, name).await,
    }
}

/// "~/x" -> "/home/me/x" (xdg-open does not expand ~). "~\\x" works too, for Windows.
fn expand_home(path: &str) -> String {
    match (path.strip_prefix('~'), dirs::home_dir()) {
        (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with('/') || rest.starts_with('\\') => {
            format!("{}{rest}", home.display())
        }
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
