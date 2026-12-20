//! Screen view: captures one monitor, scales it down, encodes it as JPEG and streams it to the
//! phone over its WebSocket. One frame is in flight at a time: the next one is captured after the
//! phone acknowledges the last, so a slow link lowers the frame rate instead of building a backlog.
//! Captures X11 on Linux (not Wayland) and GDI on Windows.
//!
//! Binary messages to the phone start with a tag byte: 0 = a JPEG frame (acknowledged with
//! screen_ack), 1 = the pointer's image, sent when its shape changes:
//! width, height, hotspot x, hotspot y (u16 little-endian), then width*height RGBA pixels.
use anyhow::{Result, anyhow};
use axum::extract::ws::Message;
use serde::Serialize;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{Notify, mpsc, watch};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Monitor {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
    #[serde(skip)]
    pub rect: Rect,
}

/// What the phone asked for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Params {
    pub max_width: u32,
    pub quality: u8,
    pub fps: u32,
    /// Index into the monitor list; None means the primary monitor.
    pub monitor: Option<usize>,
}

/// The pointer: where it is and which shape it has.
struct Pointer {
    x: i32,
    y: i32,
    visible: bool,
    /// Changes whenever the shape changes (0 = unknown).
    shape: u64,
}

/// A pointer image with straight (not premultiplied) alpha.
struct PointerImage {
    w: u16,
    h: u16,
    hot_x: u16,
    hot_y: u16,
    rgba: Vec<u8>,
}

impl PointerImage {
    fn message(&self) -> Message {
        let mut b = Vec::with_capacity(9 + self.rgba.len());
        b.push(1);
        for v in [self.w, self.h, self.hot_x, self.hot_y] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(&self.rgba);
        Message::Binary(b.into())
    }
}

/// A raw capture: BGRA (alpha ignored), top-down, `w * 4` bytes per row.
struct Raw {
    w: u32,
    h: u32,
    data: Vec<u8>,
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[allow(clippy::enum_variant_names)] // the names are the message types the phone sees
enum Out<'a> {
    ScreenInfo { monitors: &'a [Monitor], monitor: usize },
    /// Pointer position as a fraction of the monitor (null when it is on another monitor).
    ScreenCursor { cursor: Option<(f32, f32)> },
    ScreenError { message: String },
}

fn text(o: &Out) -> Message {
    Message::Text(serde_json::to_string(o).unwrap_or_default().into())
}

/// The screen stream of one connection.
pub struct Session {
    params: watch::Sender<Option<Params>>,
    ack: Arc<Notify>,
    /// Desktop rectangle of the monitor being streamed, for taps on the picture.
    rect: Arc<Mutex<Option<Rect>>>,
    task: tokio::task::JoinHandle<()>,
}

impl Session {
    pub fn spawn(out: mpsc::UnboundedSender<Message>) -> Self {
        let (params, rx) = watch::channel(None);
        let ack = Arc::new(Notify::new());
        let rect = Arc::new(Mutex::new(None));
        let task = tokio::spawn(stream(rx, ack.clone(), rect.clone(), out));
        Session { params, ack, rect, task }
    }

    pub fn start(&self, p: Params) {
        self.params.send_replace(Some(p));
    }

    pub fn stop(&self) {
        self.params.send_replace(None);
        *self.rect.lock().unwrap() = None;
    }

    pub fn ack(&self) {
        self.ack.notify_one();
    }

    /// Desktop pixel for a point given as fractions (0..1) of the streamed picture.
    pub fn point(&self, fx: f64, fy: f64) -> Result<(i32, i32)> {
        let r = self.rect.lock().unwrap().ok_or_else(|| anyhow!("the screen view isn't open"))?;
        let fx = if fx.is_finite() { fx.clamp(0.0, 1.0) } else { 0.5 };
        let fy = if fy.is_finite() { fy.clamp(0.0, 1.0) } else { 0.5 };
        Ok((
            r.x + (fx * (r.w.saturating_sub(1)) as f64).round() as i32,
            r.y + (fy * (r.h.saturating_sub(1)) as f64).round() as i32,
        ))
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.task.abort();
    }
}

struct Grabbed {
    monitors: Vec<Monitor>,
    index: usize,
    /// Scaled-down picture, None when it hasn't changed since the last frame.
    jpeg: Option<Vec<u8>>,
    hash: u64,
    cursor: Option<(f32, f32)>,
    shape: u64,
    /// Set when the pointer's shape changed.
    image: Option<PointerImage>,
}

async fn stream(
    mut params: watch::Receiver<Option<Params>>,
    ack: Arc<Notify>,
    rect: Arc<Mutex<Option<Rect>>>,
    out: mpsc::UnboundedSender<Message>,
) {
    let mut cap: Option<Capturer> = None;
    let mut last_hash = 0u64;
    let mut last_monitors: Vec<Monitor> = Vec::new();
    let mut last_index = usize::MAX;
    let mut last_cursor = None;
    let mut last_shape = 0u64;
    loop {
        let Some(p) = *params.borrow_and_update() else {
            // Paused: release the display connection and start fresh next time.
            cap = None;
            last_hash = 0;
            last_monitors.clear();
            last_index = usize::MAX;
            last_cursor = None;
            last_shape = 0;
            if params.changed().await.is_err() { return }
            continue;
        };
        let started = Instant::now();
        let mut c = cap.take();
        let res = tokio::task::spawn_blocking(move || {
            let r = (|| {
                if c.is_none() { c = Some(Capturer::new()?) }
                grab(c.as_mut().unwrap(), p, last_hash, last_shape)
            })();
            (c, r)
        })
        .await;
        let (c, res) = match res {
            Ok(v) => v,
            Err(e) => (None, Err(anyhow!("capture crashed: {e}"))),
        };
        let g = match res {
            Ok(g) => g,
            Err(e) => {
                tracing::warn!("screen: {e:#}");
                *rect.lock().unwrap() = None;
                let _ = out.send(text(&Out::ScreenError { message: format!("{e:#}") }));
                // Wait for the phone to ask again (or change something).
                if params.changed().await.is_err() { return }
                continue;
            }
        };
        cap = c;
        // A new request may have come in while capturing; use it next round.
        if params.has_changed().unwrap_or(true) { continue }

        *rect.lock().unwrap() = Some(g.monitors[g.index].rect);
        if g.monitors != last_monitors || g.index != last_index {
            let _ = out.send(text(&Out::ScreenInfo { monitors: &g.monitors, monitor: g.index }));
            last_monitors = g.monitors.clone();
            last_index = g.index;
        }
        if let Some(img) = &g.image {
            let _ = out.send(img.message());
        }
        last_shape = g.shape;
        if g.cursor != last_cursor {
            let _ = out.send(text(&Out::ScreenCursor { cursor: g.cursor }));
            last_cursor = g.cursor;
        }
        if let Some(jpeg) = g.jpeg {
            last_hash = g.hash;
            let mut msg = Vec::with_capacity(jpeg.len() + 1);
            msg.push(0);
            msg.extend_from_slice(&jpeg);
            if out.send(Message::Binary(msg.into())).is_err() { return }
            // Wait for the phone to show it, but not forever (a lost ack must not stall the view).
            tokio::select! {
                _ = ack.notified() => {},
                _ = tokio::time::sleep(Duration::from_secs(3)) => {},
                r = params.changed() => if r.is_err() { return },
            }
        }
        let interval = Duration::from_millis(1000 / p.fps.clamp(1, 20) as u64);
        if let Some(rest) = interval.checked_sub(started.elapsed()) {
            tokio::select! {
                _ = tokio::time::sleep(rest) => {},
                r = params.changed() => if r.is_err() { return },
            }
        }
    }
}

fn grab(c: &mut Capturer, p: Params, last_hash: u64, last_shape: u64) -> Result<Grabbed> {
    let monitors = c.monitors()?;
    anyhow::ensure!(!monitors.is_empty(), "no monitor found");
    let index = match p.monitor {
        Some(i) if i < monitors.len() => i,
        _ => monitors.iter().position(|m| m.primary).unwrap_or(0),
    };
    let r = monitors[index].rect;
    let raw = c.capture(r)?;
    let ptr = c.pointer()?;
    let (cx, cy) = (ptr.x, ptr.y);
    let cursor = (ptr.visible && cx >= r.x && cy >= r.y && cx < r.x + r.w as i32 && cy < r.y + r.h as i32)
        .then(|| ((cx - r.x) as f32 / r.w as f32, (cy - r.y) as f32 / r.h as f32));
    // The shape is only fetched when it changed; failing to read it isn't worth stopping for.
    let image = if ptr.shape != 0 && ptr.shape != last_shape { c.pointer_image().ok().flatten() } else { None };
    let shape = if image.is_some() || ptr.shape == last_shape { ptr.shape } else { last_shape };
    let small = downscale(&raw, p.max_width.clamp(320, 3840));
    let mut jpeg = Vec::with_capacity(small.data.len() / 8);
    jpeg_encoder::Encoder::new(&mut jpeg, p.quality.clamp(20, 95))
        .encode(&small.data, small.w as u16, small.h as u16, jpeg_encoder::ColorType::Bgra)
        .map_err(|e| anyhow!("encoding the picture failed: {e}"))?;
    let h = hash(&jpeg);
    let jpeg = (h != last_hash).then_some(jpeg);
    Ok(Grabbed { monitors, index, jpeg, hash: h, cursor, shape, image })
}

/// Shrink by a whole factor so the width fits `max_w`, averaging each block of pixels.
fn downscale(raw: &Raw, max_w: u32) -> Raw {
    let f = raw.w.div_ceil(max_w).max(1);
    if f == 1 {
        return Raw { w: raw.w, h: raw.h, data: raw.data.clone() };
    }
    let (w, h) = (raw.w / f, raw.h / f);
    let stride = raw.w as usize * 4;
    let n = f * f;
    let mut data = vec![0u8; w as usize * h as usize * 4];
    for oy in 0..h as usize {
        for ox in 0..w as usize {
            let (mut b, mut g, mut r) = (0u32, 0u32, 0u32);
            for dy in 0..f as usize {
                let row = (oy * f as usize + dy) * stride + ox * f as usize * 4;
                for px in raw.data[row..row + f as usize * 4].chunks_exact(4) {
                    b += px[0] as u32;
                    g += px[1] as u32;
                    r += px[2] as u32;
                }
            }
            let o = (oy * w as usize + ox) * 4;
            data[o] = (b / n) as u8;
            data[o + 1] = (g / n) as u8;
            data[o + 2] = (r / n) as u8;
            data[o + 3] = 255;
        }
    }
    Raw { w, h, data }
}

/// FNV-1a: only used to notice that a frame is identical to the last one.
fn hash(data: &[u8]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for chunk in data.chunks(8) {
        let mut word = [0u8; 8];
        word[..chunk.len()].copy_from_slice(chunk);
        h ^= u64::from_le_bytes(word);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

// ---------------------------------------------------------------- Linux (X11)

#[cfg(unix)]
struct Capturer {
    conn: x11rb::rust_connection::RustConnection,
    root: u32,
    /// The XFixes extension gives the pointer's image; without it the phone draws a plain arrow.
    xfixes: bool,
    last_image: Option<x11rb::protocol::xfixes::GetCursorImageReply>,
}

#[cfg(unix)]
impl Capturer {
    fn new() -> Result<Self> {
        // A systemd service may lack XDG_SESSION_TYPE, so WAYLAND_DISPLAY counts too.
        if std::env::var("XDG_SESSION_TYPE").is_ok_and(|t| t.eq_ignore_ascii_case("wayland"))
            || std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
        {
            anyhow::bail!("the screen view needs an X11 session; this desktop is running Wayland");
        }
        let (conn, screen) = x11rb::connect(None).map_err(|e| anyhow!("can't open the display: {e}"))?;
        let root = x11rb::connection::Connection::setup(&conn).roots[screen].root;
        use x11rb::protocol::xfixes::ConnectionExt as _;
        let xfixes = conn.xfixes_query_version(4, 0).ok().and_then(|c| c.reply().ok()).is_some();
        Ok(Capturer { conn, root, xfixes, last_image: None })
    }

    fn monitors(&mut self) -> Result<Vec<Monitor>> {
        use x11rb::protocol::{randr::ConnectionExt as _, xproto::ConnectionExt as _};
        let list = self.conn.randr_get_monitors(self.root, true).ok().and_then(|c| c.reply().ok());
        let mut out = Vec::new();
        if let Some(list) = list {
            for (i, m) in list.monitors.iter().enumerate() {
                let name = self.conn.get_atom_name(m.name).ok().and_then(|c| c.reply().ok())
                    .map(|r| String::from_utf8_lossy(&r.name).into_owned())
                    .unwrap_or_else(|| format!("Display {}", i + 1));
                out.push(Monitor {
                    name,
                    width: m.width as u32,
                    height: m.height as u32,
                    primary: m.primary,
                    rect: Rect { x: m.x as i32, y: m.y as i32, w: m.width as u32, h: m.height as u32 },
                });
            }
        }
        if out.is_empty() {
            let g = self.conn.get_geometry(self.root)?.reply()?;
            out.push(Monitor {
                name: "Screen".into(),
                width: g.width as u32,
                height: g.height as u32,
                primary: true,
                rect: Rect { x: 0, y: 0, w: g.width as u32, h: g.height as u32 },
            });
        }
        Ok(out)
    }

    fn capture(&mut self, r: Rect) -> Result<Raw> {
        use x11rb::protocol::xproto::{ConnectionExt as _, ImageFormat};
        let reply = self.conn
            .get_image(ImageFormat::Z_PIXMAP, self.root, r.x as i16, r.y as i16, r.w as u16, r.h as u16, !0)?
            .reply()
            .map_err(|e| anyhow!("reading the screen failed: {e}"))?;
        let bpp = x11rb::connection::Connection::setup(&self.conn).pixmap_formats.iter()
            .find(|f| f.depth == reply.depth)
            .map(|f| f.bits_per_pixel)
            .unwrap_or(0);
        anyhow::ensure!(bpp == 32, "unsupported screen format ({} bits per pixel)", bpp);
        let row = r.w as usize * 4;
        anyhow::ensure!(reply.data.len() >= row * r.h as usize, "short screen image");
        let mut data = reply.data;
        data.truncate(row * r.h as usize);
        Ok(Raw { w: r.w, h: r.h, data })
    }

    fn pointer(&mut self) -> Result<Pointer> {
        use x11rb::protocol::{xfixes::ConnectionExt as _, xproto::ConnectionExt as _};
        if self.xfixes && let Ok(img) = self.conn.xfixes_get_cursor_image()?.reply() {
            let p = Pointer { x: img.x as i32, y: img.y as i32, visible: true, shape: img.cursor_serial as u64 + 1 };
            self.last_image = Some(img);
            return Ok(p);
        }
        let p = self.conn.query_pointer(self.root)?.reply()?;
        Ok(Pointer { x: p.root_x as i32, y: p.root_y as i32, visible: true, shape: 0 })
    }

    fn pointer_image(&mut self) -> Result<Option<PointerImage>> {
        let Some(img) = self.last_image.take() else { return Ok(None) };
        let mut rgba = Vec::with_capacity(img.cursor_image.len() * 4);
        for &p in &img.cursor_image {
            // Premultiplied ARGB -> straight RGBA.
            let a = p >> 24;
            let un = |c: u32| (c * 255 + a / 2).checked_div(a).unwrap_or(0).min(255) as u8;
            rgba.extend_from_slice(&[un((p >> 16) & 0xff), un((p >> 8) & 0xff), un(p & 0xff), a as u8]);
        }
        Ok(Some(PointerImage { w: img.width, h: img.height, hot_x: img.xhot, hot_y: img.yhot, rgba }))
    }
}

// ---------------------------------------------------------------- Windows (GDI)

#[cfg(windows)]
struct Capturer;

#[cfg(windows)]
impl Capturer {
    fn new() -> Result<Self> {
        Ok(Capturer)
    }

    fn monitors(&mut self) -> Result<Vec<Monitor>> {
        use windows::Win32::Foundation::{LPARAM, RECT};
        use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW};
        use windows::core::BOOL;

        unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
            let list = unsafe { &mut *(data.0 as *mut Vec<Monitor>) };
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
            if unsafe { GetMonitorInfoW(m, &mut info.monitorInfo) }.as_bool() {
                let rc = info.monitorInfo.rcMonitor;
                let len = info.szDevice.iter().position(|&c| c == 0).unwrap_or(info.szDevice.len());
                let name = String::from_utf16_lossy(&info.szDevice[..len]).trim_start_matches(r"\\.\").to_string();
                let (w, h) = ((rc.right - rc.left) as u32, (rc.bottom - rc.top) as u32);
                list.push(Monitor {
                    name,
                    width: w,
                    height: h,
                    primary: info.monitorInfo.dwFlags & 1 != 0, // MONITORINFOF_PRIMARY
                    rect: Rect { x: rc.left, y: rc.top, w, h },
                });
            }
            true.into()
        }

        let mut list: Vec<Monitor> = Vec::new();
        unsafe { EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut list as *mut _ as isize)) }
            .ok()
            .map_err(|e| anyhow!("listing monitors failed: {e}"))?;
        Ok(list)
    }

    fn capture(&mut self, r: Rect) -> Result<Raw> {
        use windows::Win32::Graphics::Gdi::*;
        unsafe {
            let screen = GetDC(None);
            anyhow::ensure!(!screen.is_invalid(), "can't read the screen");
            let mem = CreateCompatibleDC(Some(screen));
            let bmp = CreateCompatibleBitmap(screen, r.w as i32, r.h as i32);
            let old = SelectObject(mem, bmp.into());
            let copied = BitBlt(mem, 0, 0, r.w as i32, r.h as i32, Some(screen), r.x, r.y, SRCCOPY);
            let mut info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: r.w as i32,
                    biHeight: -(r.h as i32), // top-down rows
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut data = vec![0u8; r.w as usize * r.h as usize * 4];
            SelectObject(mem, old);
            let lines = GetDIBits(mem, bmp, 0, r.h, Some(data.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(mem);
            ReleaseDC(None, screen);
            // Fails on the secure desktop (lock screen, UAC prompts).
            anyhow::ensure!(copied.is_ok() && lines == r.h as i32, "can't read the screen (is the PC locked?)");
            Ok(Raw { w: r.w, h: r.h, data })
        }
    }

    fn pointer(&mut self) -> Result<Pointer> {
        use windows::Win32::UI::WindowsAndMessaging::{CURSOR_SHOWING, CURSORINFO, GetCursorInfo};
        let mut ci = CURSORINFO { cbSize: std::mem::size_of::<CURSORINFO>() as u32, ..Default::default() };
        // Fails on the secure desktop; report the pointer as hidden then.
        if unsafe { GetCursorInfo(&mut ci) }.is_err() {
            return Ok(Pointer { x: 0, y: 0, visible: false, shape: 0 });
        }
        Ok(Pointer {
            x: ci.ptScreenPos.x,
            y: ci.ptScreenPos.y,
            visible: ci.flags.0 & CURSOR_SHOWING.0 != 0 && !ci.hCursor.is_invalid(),
            shape: ci.hCursor.0 as usize as u64,
        })
    }

    /// Draws the current pointer on black and on white; the difference gives its transparency.
    fn pointer_image(&mut self) -> Result<Option<PointerImage>> {
        use windows::Win32::Graphics::Gdi::*;
        use windows::Win32::UI::WindowsAndMessaging::{CURSORINFO, DI_NORMAL, DrawIconEx, GetCursorInfo, GetIconInfo, HICON, ICONINFO};
        unsafe {
            let mut ci = CURSORINFO { cbSize: std::mem::size_of::<CURSORINFO>() as u32, ..Default::default() };
            GetCursorInfo(&mut ci)?;
            if ci.hCursor.is_invalid() { return Ok(None) }
            let icon = HICON(ci.hCursor.0);
            let mut ii = ICONINFO::default();
            GetIconInfo(icon, &mut ii)?;
            let mut bm = BITMAP::default();
            let (w, h) = if !ii.hbmColor.is_invalid()
                && GetObjectW(ii.hbmColor.into(), std::mem::size_of::<BITMAP>() as i32, Some((&mut bm as *mut BITMAP).cast())) != 0
            {
                (bm.bmWidth, bm.bmHeight)
            } else if GetObjectW(ii.hbmMask.into(), std::mem::size_of::<BITMAP>() as i32, Some((&mut bm as *mut BITMAP).cast())) != 0 {
                (bm.bmWidth, bm.bmHeight / 2) // monochrome: AND mask above XOR mask
            } else {
                (32, 32)
            };
            if !ii.hbmColor.is_invalid() { let _ = DeleteObject(ii.hbmColor.into()); }
            if !ii.hbmMask.is_invalid() { let _ = DeleteObject(ii.hbmMask.into()); }
            anyhow::ensure!(w > 0 && h > 0 && w <= 256 && h <= 256, "odd pointer size");

            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let dc = CreateCompatibleDC(None);
            let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
            let bmp = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let old = SelectObject(dc, bmp.into());
            let n = (w * h * 4) as usize;
            let draw = |bg: u8| -> Vec<u8> {
                std::ptr::write_bytes(bits as *mut u8, bg, n);
                let _ = DrawIconEx(dc, 0, 0, icon, w, h, 0, None, DI_NORMAL);
                let _ = GdiFlush();
                std::slice::from_raw_parts(bits as *const u8, n).to_vec()
            };
            let black = draw(0);
            let white = draw(255);
            SelectObject(dc, old);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(dc);

            let mut rgba = Vec::with_capacity(n);
            for (b, wh) in black.chunks_exact(4).zip(white.chunks_exact(4)) {
                let diff = wh[1] as i32 - b[1] as i32;
                if diff < 0 {
                    // Inverting pixel (e.g. the text cursor): show it as solid black.
                    rgba.extend_from_slice(&[0, 0, 0, 255]);
                    continue;
                }
                let a = (255 - diff) as u32;
                let un = |c: u8| (c as u32 * 255 + a / 2).checked_div(a).unwrap_or(0).min(255) as u8;
                rgba.extend_from_slice(&[un(b[2]), un(b[1]), un(b[0]), a as u8]);
            }
            Ok(Some(PointerImage { w: w as u16, h: h as u16, hot_x: ii.xHotspot as u16, hot_y: ii.yHotspot as u16, rgba }))
        }
    }
}

/// Use real pixels everywhere: otherwise, on a scaled display, captures, monitor sizes and pointer
/// positions are all in scaled units and taps on the picture land in the wrong place.
#[cfg(windows)]
pub fn init_dpi_awareness() {
    use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downscale_averages_blocks() {
        // 4x2 image: left 2x2 block black, right 2x2 block white.
        let mut data = Vec::new();
        for _ in 0..2 {
            data.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0, 255, 255, 255, 0, 255, 255, 255, 0]);
        }
        let small = downscale(&Raw { w: 4, h: 2, data }, 2);
        assert_eq!((small.w, small.h), (2, 1));
        assert_eq!(small.data, vec![0, 0, 0, 255, 255, 255, 255, 255]);
    }

    #[test]
    fn point_maps_into_monitor() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let (tx, _rx) = mpsc::unbounded_channel();
            let s = Session::spawn(tx);
            assert!(s.point(0.5, 0.5).is_err());
            *s.rect.lock().unwrap() = Some(Rect { x: 1920, y: 0, w: 1281, h: 721 });
            assert_eq!(s.point(0.0, 0.0).unwrap(), (1920, 0));
            assert_eq!(s.point(1.0, 1.0).unwrap(), (3200, 720));
            assert_eq!(s.point(0.5, 2.0).unwrap(), (2560, 720));
        });
    }
}
