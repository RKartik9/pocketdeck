//! Pairing without a terminal: /pair shows the QR codes in a browser on this PC, and
//! `pocketdeck open` (the app-menu / Start-menu entry) starts the server and opens that page.
use crate::config::Config;
use crate::state::Shared;
use anyhow::{Result, bail};
use axum::{
    extract::{ConnectInfo, State},
    http::{HeaderMap, StatusCode, header},
    response::{Html, IntoResponse, Response},
};
use std::{net::SocketAddr, time::Duration};

/// True only for a browser on this PC: a loopback peer, a localhost Host header (so a web page
/// can't reach this through DNS rebinding), and no proxy headers (`tailscale serve` also
/// connects from loopback, on behalf of other devices).
pub fn is_local_request(peer: &SocketAddr, headers: &HeaderMap) -> bool {
    if !peer.ip().is_loopback() {
        return false;
    }
    let proxied = headers.keys().any(|k| {
        let k = k.as_str();
        k == "x-forwarded-for" || k == "x-forwarded-host" || k == "forwarded" || k.starts_with("tailscale-")
    });
    if proxied {
        return false;
    }
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or("");
    let name = match host.rsplit_once(':') {
        Some((h, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => h,
        _ => host,
    };
    matches!(name, "localhost" | "127.0.0.1" | "[::1]")
}

/// (label, pairing URL with token) for each way the phone can reach this PC.
pub fn pairing_links(cfg: &Config) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    if let Some(ip) = crate::lan_ip() {
        out.push(("Same Wi-Fi", format!("http://{ip}:{}/?t={}", cfg.port, cfg.token)));
    }
    if let Some(name) = crate::tailscale_name() {
        out.push(("Tailscale", format!("https://{name}/?t={}", cfg.token)));
    }
    out
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn qr_svg(data: &str) -> String {
    let Ok(code) = qrcode::QrCode::new(data.as_bytes()) else { return String::new() };
    let svg = code
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(260, 260)
        .dark_color(qrcode::render::svg::Color("#000"))
        .light_color(qrcode::render::svg::Color("#fff"))
        .quiet_zone(true)
        .build();
    // Drop the XML declaration; the <svg> goes inline.
    svg.find("<svg").map(|i| svg[i..].to_string()).unwrap_or(svg)
}

const NETWORK_TIP: &str = if cfg!(windows) {
    "Windows only lets phones connect on networks marked <b>Private</b>. Open Settings → Network &amp; internet → \
     your Wi-Fi, and set <b>Network profile type</b> to <b>Private network</b>."
} else {
    "If a firewall is on, allow port 7878 (for example <code>sudo ufw allow 7878/tcp</code>). \
     Mouse and keyboard control needs an X11 session (on Ubuntu, choose “Ubuntu on Xorg” at the login screen)."
};

fn render(links: &[(&str, String)]) -> String {
    let mut cards = String::new();
    for (label, url) in links {
        cards.push_str(&format!(
            r#"<section class="card"><h2>{}</h2><div class="qr">{}</div><p class="url">{}</p></section>"#,
            esc(label),
            qr_svg(url),
            esc(url)
        ));
    }
    if links.is_empty() {
        cards = r#"<section class="card"><h2>No network found</h2><p>Connect this PC to Wi-Fi or a network cable, then reload this page.</p></section>"#.into();
    }
    format!(
        r#"<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<meta name="referrer" content="no-referrer"><title>Pair your phone · Pocketdeck</title>
<style>
:root{{color-scheme:dark;font-family:ui-sans-serif,system-ui,"Segoe UI",Roboto,sans-serif}}
body{{margin:0;background:#0a0a0b;color:#f4f4f5;line-height:1.5}}
main{{max-width:760px;margin:0 auto;padding:40px 24px 64px}}
h1{{font-size:28px;margin:0 0 6px}} h2{{font-size:15px;margin:0 0 12px;color:#a1a1aa;font-weight:600}}
.lead{{color:#a1a1aa;margin:0 0 28px}}
.cards{{display:flex;flex-wrap:wrap;gap:20px}}
.card{{background:#141416;border-radius:22px;padding:20px;flex:1 1 300px}}
.qr svg{{width:100%;max-width:300px;height:auto;border-radius:12px}}
.url{{font-family:ui-monospace,Consolas,monospace;font-size:12px;color:#63636b;word-break:break-all;margin:12px 0 0}}
ol{{padding-left:20px}} li{{margin:6px 0}}
.note{{background:#141416;border-radius:14px;padding:14px 16px;color:#a1a1aa;font-size:14px;margin-top:20px}}
.warn{{color:#ffc53d}} code{{font-size:13px}}
</style></head><body><main>
<h1>Pair your phone</h1>
<p class="lead">Pocketdeck is running. Connect your phone to the same Wi-Fi as this PC, then:</p>
<ol>
<li>Open the phone's camera and point it at a code below.</li>
<li>Tap the link that appears. Pocketdeck opens, already signed in.</li>
<li>Add it to your home screen: on Android, browser menu → <b>Add to Home screen</b>; on iPhone, Share → <b>Add to Home Screen</b>.</li>
</ol>
<div class="cards">{cards}</div>
<p class="note"><b>Page doesn't open on the phone?</b> Check the phone is on the same Wi-Fi. {tip}</p>
<p class="note warn">Keep these codes private: anyone who scans one can control this PC. To sign out every phone, run <code>pocketdeck rotate-token</code>, or use System → Security in the app.</p>
</main></body></html>"#,
        tip = NETWORK_TIP
    )
}

pub async fn page(State(st): State<Shared>, ConnectInfo(peer): ConnectInfo<SocketAddr>, headers: HeaderMap) -> Response {
    if !is_local_request(&peer, &headers) {
        return (StatusCode::FORBIDDEN, "The pairing page only opens in a browser on the PC running Pocketdeck.").into_response();
    }
    let cfg = st.cfg.read().await.clone();
    // pairing_links may run the tailscale CLI.
    let links = tokio::task::spawn_blocking(move || pairing_links(&cfg)).await.unwrap_or_default();
    (
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::X_FRAME_OPTIONS, "DENY"),
            (header::REFERRER_POLICY, "no-referrer"),
        ],
        Html(render(&links)),
    )
        .into_response()
}

fn is_listening(port: u16) -> bool {
    std::net::TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_millis(300)).is_ok()
}

/// Start the background server if it isn't running.
fn start_server() -> Result<()> {
    #[cfg(unix)]
    {
        let ok = std::process::Command::new("systemctl").args(["--user", "start", "pocketdeck.service"]).status()?.success();
        if !ok {
            bail!("couldn't start the pocketdeck service (systemctl --user start pocketdeck)");
        }
    }
    #[cfg(windows)]
    {
        let launcher = std::env::current_exe()?.with_file_name("pocketdeckw.exe");
        std::process::Command::new(&launcher).spawn().map_err(|e| anyhow::anyhow!("{}: {e}", launcher.display()))?;
    }
    Ok(())
}

/// `pocketdeck open`: make sure the server runs, then show the pairing page in the browser.
pub fn open_command(cfg: &Config) -> Result<()> {
    if !is_listening(cfg.port) {
        start_server()?;
        let mut tries = 0;
        while !is_listening(cfg.port) {
            tries += 1;
            if tries > 60 {
                bail!("Pocketdeck didn't start. See the log for details.");
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }
    crate::platform::open_in_browser(&format!("http://localhost:{}/pair", cfg.port))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        let mut m = HeaderMap::new();
        for (k, v) in pairs {
            m.insert(*k, v.parse().unwrap());
        }
        m
    }

    #[test]
    fn local_only() {
        let lo: SocketAddr = "127.0.0.1:5000".parse().unwrap();
        let lan: SocketAddr = "192.168.1.5:5000".parse().unwrap();
        assert!(is_local_request(&lo, &h(&[("host", "localhost:7878")])));
        assert!(is_local_request(&lo, &h(&[("host", "127.0.0.1:7878")])));
        assert!(is_local_request(&"[::1]:5000".parse().unwrap(), &h(&[("host", "[::1]:7878")])));
        assert!(!is_local_request(&lan, &h(&[("host", "localhost:7878")])));
        // DNS rebinding: loopback peer but a foreign Host.
        assert!(!is_local_request(&lo, &h(&[("host", "evil.example:7878")])));
        // tailscale serve proxies from loopback.
        assert!(!is_local_request(&lo, &h(&[("host", "localhost:7878"), ("x-forwarded-for", "100.64.0.2")])));
        assert!(!is_local_request(&lo, &h(&[("host", "localhost:7878"), ("tailscale-user-login", "a@b")])));
        assert!(!is_local_request(&lo, &h(&[])));
    }
}
