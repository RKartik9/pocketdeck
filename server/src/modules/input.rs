//! Mouse and keyboard injection via enigo (X11). enigo runs on its own thread.
use anyhow::{Result, anyhow};
use enigo::{Axis, Button, Coordinate, Direction, Enigo, Key, Keyboard, Mouse, Settings};
use std::sync::mpsc;

#[derive(Debug)]
pub enum InputCmd {
    Move { dx: i32, dy: i32 },
    /// Absolute desktop position (pixels).
    MoveTo { x: i32, y: i32 },
    Click { button: Button, count: u8 },
    ButtonDown(Button),
    ButtonUp(Button),
    Scroll { dx: i32, dy: i32 },
    Text(String),
    /// Key combo: modifiers are pressed, the last key tapped, then released in reverse.
    Combo(Vec<Key>),
}

#[derive(Clone)]
pub struct Input {
    tx: mpsc::Sender<InputCmd>,
}

impl Input {
    pub fn spawn() -> Self {
        let (tx, rx) = mpsc::channel::<InputCmd>();
        std::thread::Builder::new()
            .name("input".into())
            .spawn(move || {
                let mut enigo: Option<Enigo> = None;
                while let Ok(cmd) = rx.recv() {
                    if enigo.is_none() {
                        match Enigo::new(&Settings::default()) {
                            Ok(e) => enigo = Some(e),
                            Err(e) => {
                                tracing::error!("cannot open display for input: {e:?}");
                                continue;
                            }
                        }
                    }
                    let e = enigo.as_mut().unwrap();
                    if let Err(err) = run(e, cmd) {
                        tracing::warn!("input error: {err:?}");
                        // Reconnect next time (display may have restarted).
                        enigo = None;
                    }
                }
            })
            .expect("spawn input thread");
        Input { tx }
    }

    pub fn send(&self, cmd: InputCmd) {
        let _ = self.tx.send(cmd);
    }
}

fn run(e: &mut Enigo, cmd: InputCmd) -> enigo::InputResult<()> {
    match cmd {
        InputCmd::Move { dx, dy } => e.move_mouse(dx, dy, Coordinate::Rel),
        // enigo's absolute moves on Windows only cover the main display; SetCursorPos takes
        // desktop coordinates, so other monitors work too.
        #[cfg(windows)]
        InputCmd::MoveTo { x, y } => {
            let _ = e;
            unsafe { windows::Win32::UI::WindowsAndMessaging::SetCursorPos(x, y) }
                .map_err(|_| enigo::InputError::Simulate("SetCursorPos failed"))
        }
        #[cfg(not(windows))]
        InputCmd::MoveTo { x, y } => e.move_mouse(x, y, Coordinate::Abs),
        InputCmd::Click { button, count } => {
            for _ in 0..count.max(1) {
                e.button(button, Direction::Click)?;
            }
            Ok(())
        }
        InputCmd::ButtonDown(b) => e.button(b, Direction::Press),
        InputCmd::ButtonUp(b) => e.button(b, Direction::Release),
        InputCmd::Scroll { dx, dy } => {
            if dy != 0 {
                e.scroll(dy, Axis::Vertical)?;
            }
            if dx != 0 {
                e.scroll(dx, Axis::Horizontal)?;
            }
            Ok(())
        }
        InputCmd::Text(t) => e.text(&t),
        InputCmd::Combo(keys) => {
            let Some((last, mods)) = keys.split_last() else { return Ok(()) };
            for m in mods {
                e.key(*m, Direction::Press)?;
            }
            let r = e.key(*last, Direction::Click);
            for m in mods.iter().rev() {
                e.key(*m, Direction::Release)?;
            }
            r
        }
    }
}

pub fn parse_button(s: &str) -> Button {
    match s {
        "right" => Button::Right,
        "middle" => Button::Middle,
        _ => Button::Left,
    }
}

pub fn parse_key(name: &str) -> Result<Key> {
    let n = name.trim().to_lowercase();
    let k = match n.as_str() {
        "ctrl" | "control" => Key::Control,
        "alt" => Key::Alt,
        "shift" => Key::Shift,
        "super" | "meta" | "win" | "cmd" => Key::Meta,
        "enter" | "return" => Key::Return,
        "esc" | "escape" => Key::Escape,
        "tab" => Key::Tab,
        "backspace" => Key::Backspace,
        "delete" | "del" => Key::Delete,
        "space" => Key::Space,
        "up" => Key::UpArrow,
        "down" => Key::DownArrow,
        "left" => Key::LeftArrow,
        "right" => Key::RightArrow,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" | "pgup" => Key::PageUp,
        "pagedown" | "pgdn" => Key::PageDown,
        "print" | "printscreen" => Key::PrintScr,
        "insert" => Key::Insert,
        "capslock" => Key::CapsLock,
        "volumeup" => Key::VolumeUp,
        "volumedown" => Key::VolumeDown,
        "volumemute" => Key::VolumeMute,
        "playpause" => Key::MediaPlayPause,
        "nexttrack" => Key::MediaNextTrack,
        "prevtrack" => Key::MediaPrevTrack,
        "plus" => Key::Unicode('+'),
        f if f.starts_with('f') && f.len() > 1 && f[1..].chars().all(|c| c.is_ascii_digit()) => {
            match f[1..].parse::<u8>().unwrap_or(0) {
                1 => Key::F1, 2 => Key::F2, 3 => Key::F3, 4 => Key::F4, 5 => Key::F5, 6 => Key::F6,
                7 => Key::F7, 8 => Key::F8, 9 => Key::F9, 10 => Key::F10, 11 => Key::F11, 12 => Key::F12,
                _ => return Err(anyhow!("unknown key {name}")),
            }
        }
        _ => {
            let mut chars = name.trim().chars();
            match (chars.next(), chars.next()) {
                // Use lowercase so ctrl+T doesn't add an implicit shift.
                (Some(c), None) => Key::Unicode(c.to_ascii_lowercase()),
                _ => return Err(anyhow!("unknown key {name}")),
            }
        }
    };
    Ok(k)
}

/// "ctrl+alt+t" -> [Control, Alt, t]
pub fn parse_combo(s: &str) -> Result<Vec<Key>> {
    let parts: Vec<&str> = if s.trim() == "+" { vec!["+"] } else { s.split('+').filter(|p| !p.is_empty()).collect() };
    if parts.is_empty() {
        return Err(anyhow!("empty key combo"));
    }
    parts.into_iter().map(parse_key).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn combos() {
        assert_eq!(parse_combo("ctrl+alt+t").unwrap(), vec![Key::Control, Key::Alt, Key::Unicode('t')]);
        assert_eq!(parse_combo("Super").unwrap(), vec![Key::Meta]);
        assert_eq!(parse_combo("f11").unwrap(), vec![Key::F11]);
        assert!(parse_combo("nonsense").is_err());
    }
}
