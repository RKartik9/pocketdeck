//! Windows launcher: runs pocketdeck.exe (next to this file) with no console window, writes
//! its output to %LOCALAPPDATA%\pocketdeck\pocketdeck.log, and starts it again if it stops.
//! Started at sign-in from the Startup folder (see scripts/install.ps1 and packaging/windows).
//! `pocketdeckw.exe --open` starts it if needed and opens the pairing page in the browser.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() {
    eprintln!("pocketdeckw is the Windows launcher. On Linux, run pocketdeck (or use the systemd service).");
    std::process::exit(1);
}

#[cfg(windows)]
fn main() {
    use std::{
        fs::OpenOptions,
        os::windows::{io::AsRawHandle, process::CommandExt},
        process::{Command, Stdio},
        time::{Duration, Instant},
    };
    use windows::{
        Win32::{
            Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE},
            System::{
                JobObjects::{
                    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                    JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
                    JobObjectExtendedLimitInformation, SetInformationJobObject,
                },
                Threading::CreateMutexW,
            },
        },
        core::w,
    };
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let exe = std::env::current_exe().expect("own path").with_file_name("pocketdeck.exe");

    // Start-menu shortcut: start the server if needed and show the pairing page.
    if std::env::args().nth(1).as_deref() == Some("--open") {
        let _ = Command::new(&exe).arg("open").creation_flags(CREATE_NO_WINDOW).status();
        return;
    }

    // One launcher per user session.
    let _mutex = unsafe { CreateMutexW(None, true, w!("Local\\PocketdeckLauncher")) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        return;
    }

    let log_dir = dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("pocketdeck");
    let _ = std::fs::create_dir_all(&log_dir);
    let log_path = log_dir.join("pocketdeck.log");

    // The server dies with this launcher; programs it starts (deck buttons) don't.
    let job = unsafe {
        let job = CreateJobObjectW(None, None).expect("job object");
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK;
        let _ = SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const _,
            std::mem::size_of_val(&info) as u32,
        );
        job
    };

    let mut backoff = Duration::from_secs(2);
    loop {
        // Start a fresh log once it gets big.
        let big = std::fs::metadata(&log_path).map(|m| m.len() > 5 << 20).unwrap_or(false);
        let log = OpenOptions::new().create(true).append(!big).write(true).truncate(big).open(&log_path);
        let (out, err) = match log.and_then(|f| Ok((f.try_clone()?, f))) {
            Ok((a, b)) => (Stdio::from(a), Stdio::from(b)),
            Err(_) => (Stdio::null(), Stdio::null()),
        };
        let started = Instant::now();
        let child = Command::new(&exe)
            .env("NO_COLOR", "1")
            .stdin(Stdio::null())
            .stdout(out)
            .stderr(err)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
        let status = match child {
            Ok(mut c) => {
                unsafe {
                    let _ = AssignProcessToJobObject(job, HANDLE(c.as_raw_handle()));
                }
                c.wait().ok()
            }
            Err(_) => None,
        };
        if status.is_some_and(|s| s.success()) {
            return; // Stopped on purpose.
        }
        // Restart; back off if it keeps failing straight away (e.g. the port is taken).
        backoff = if started.elapsed() > Duration::from_secs(30) { Duration::from_secs(2) } else { (backoff * 2).min(Duration::from_secs(60)) };
        std::thread::sleep(backoff);
    }
}
