//! Small OS-specific pieces shared by the rest of the server.

/// What media and lock controls talk to: the D-Bus session bus on Linux.
#[cfg(unix)]
pub type Session = zbus::Connection;

/// Windows has no session bus: media uses WinRT and lock uses Win32 directly.
#[cfg(windows)]
#[derive(Debug, Default)]
pub struct Session;

pub async fn open_session() -> Option<Session> {
    #[cfg(unix)]
    {
        match zbus::Connection::session().await {
            Ok(c) => Some(c),
            Err(e) => {
                tracing::warn!("no D-Bus session bus ({e}); media and lock controls disabled");
                None
            }
        }
    }
    #[cfg(windows)]
    {
        Some(Session)
    }
}

/// Restart the background server so it picks up a changed token.
pub fn restart_server() {
    #[cfg(unix)]
    {
        let _ = std::process::Command::new("systemctl").args(["--user", "try-restart", "pocketdeck.service"]).status();
    }
    #[cfg(windows)]
    {
        // Stop every other pocketdeck.exe; pocketdeckw.exe (the launcher) starts it again.
        use std::os::windows::process::CommandExt;
        let me = std::process::id();
        let _ = std::process::Command::new("taskkill")
            .args(["/F", "/IM", "pocketdeck.exe", "/FI", &format!("PID ne {me}")])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(win::CREATE_NO_WINDOW)
            .status();
    }
}

/// Open a URL in the default browser.
pub fn open_in_browser(url: &str) -> anyhow::Result<()> {
    #[cfg(unix)]
    {
        std::process::Command::new("xdg-open").arg(url).spawn()?;
        Ok(())
    }
    #[cfg(windows)]
    {
        use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        use windows::core::{HSTRING, w};
        let r = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(url), None, None, SW_SHOWNORMAL) };
        // Values above 32 mean success.
        if r.0 as isize <= 32 {
            anyhow::bail!("couldn't open {url}");
        }
        Ok(())
    }
}

#[cfg(windows)]
pub mod win {
    use anyhow::Result;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize};
    use windows::core::PWSTR;

    pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    pub const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

    /// COM initialised (multithreaded) for as long as this lives.
    pub struct Com;

    impl Com {
        pub fn init() -> Result<Com> {
            unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
            Ok(Com)
        }
    }

    impl Drop for Com {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }

    /// Run blocking COM / WinRT code on a worker thread with COM initialised.
    pub async fn blocking<T, F>(f: F) -> Result<T>
    where
        F: FnOnce() -> Result<T> + Send + 'static,
        T: Send + 'static,
    {
        tokio::task::spawn_blocking(move || {
            let _com = Com::init()?;
            f()
        })
        .await?
    }

    /// Copy a COM-allocated string and free it.
    pub unsafe fn take_pwstr(p: PWSTR) -> String {
        if p.is_null() {
            return String::new();
        }
        let s = unsafe { p.to_string() }.unwrap_or_default();
        unsafe { CoTaskMemFree(Some(p.0 as *const _)) };
        s
    }
}
