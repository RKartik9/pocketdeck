mod auth;
mod config;
mod login;
mod modules;
mod pair;
mod platform;
mod state;
mod ws;

use anyhow::{Context, Result};
use axum::{
    Json, Router,
    body::Body,
    extract::{Query, State},
    http::{StatusCode, Uri, header},
    middleware,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use config::Config;
use modules::{audio, input::Input, stats::StatsReader};
use rust_embed::RustEmbed;
use state::{AppState, ServerMsg, Shared};
use std::{collections::HashMap, net::SocketAddr, sync::Arc, time::Duration};
use tokio::sync::{Notify, RwLock, broadcast};

#[derive(RustEmbed)]
#[folder = "../web/dist/"]
struct Assets;

const HELP: &str = "pocketdeck: control this PC from your phone

USAGE:
    pocketdeck [--port N] [--bind ADDR]   run the server
    pocketdeck pair                       print the pairing QR code and URLs
    pocketdeck open                       start the server if needed and show the pairing page in a browser
    pocketdeck rotate-token               make a new token (logs out every phone)
    pocketdeck set-password               set the password for logging in from a browser
    pocketdeck clear-password             turn password login off
    pocketdeck screen on|off              let the paired phone see this PC's screen (off by default)
";

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut cfg = Config::load_or_create()?;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                print!("{HELP}");
                return Ok(());
            }
            "pair" => {
                print_pairing(&cfg, true);
                return Ok(());
            }
            "open" => return pair::open_command(&cfg),
            "rotate-token" => {
                cfg = Config::update(|c| {
                    c.token = config::new_token()?;
                    Ok(())
                })?;
                platform::restart_server();
                println!("New token saved and the server restarted. Pair your phone again.");
                print_pairing(&cfg, true);
                return Ok(());
            }
            "set-password" => {
                let pw = rpassword::prompt_password(format!("New password (at least {} characters): ", config::MIN_PASSWORD_LEN))?;
                let again = rpassword::prompt_password("Repeat it: ")?;
                anyhow::ensure!(pw == again, "passwords don't match; nothing changed");
                let hash = config::hash_password(&pw)?;
                Config::update(|c| {
                    c.password_hash = Some(hash);
                    c.token = config::new_token()?;
                    Ok(())
                })?;
                // Apply the new token now (the old one may be in use by phones).
                platform::restart_server();
                println!("Password set. Open the Pocketdeck address on a phone and log in with it.");
                println!("Phones that were already paired have been logged out.");
                return Ok(());
            }
            "clear-password" => {
                Config::update(|c| {
                    c.password_hash = None;
                    Ok(())
                })?;
                println!("Password login turned off. Phones can still pair with the QR code (pocketdeck pair).");
                return Ok(());
            }
            "screen" => {
                let on = match args.get(i + 1).map(String::as_str) {
                    Some("on") => true,
                    Some("off") => false,
                    None => {
                        println!("Screen view is {}.", if cfg.screen { "on" } else { "off" });
                        println!("Turn it on or off with `pocketdeck screen on` or `pocketdeck screen off`.");
                        return Ok(());
                    }
                    Some(other) => anyhow::bail!("expected `on` or `off`, not {other}"),
                };
                Config::update(|c| {
                    c.screen = on;
                    Ok(())
                })?;
                platform::restart_server();
                if on {
                    println!("Screen view turned on. The paired phone can now see this PC's screen from the Trackpad tab.");
                } else {
                    println!("Screen view turned off.");
                }
                return Ok(());
            }
            "--port" => {
                i += 1;
                cfg.port = args.get(i).context("--port needs a value")?.parse()?;
            }
            "--bind" => {
                i += 1;
                cfg.bind = args.get(i).context("--bind needs a value")?.clone();
            }
            other => anyhow::bail!("unknown argument {other}\n\n{HELP}"),
        }
        i += 1;
    }

    #[cfg(windows)]
    modules::screen::init_dpi_awareness();
    let session = platform::open_session().await;

    let (tx, _) = broadcast::channel(256);
    let st: Shared = Arc::new(AppState {
        cfg: RwLock::new(cfg.clone()),
        tx,
        audio: RwLock::new(None),
        media: RwLock::new(Default::default()),
        preferred_player: RwLock::new(None),
        media_poke: Notify::new(),
        stats: RwLock::new(None),
        brightness: RwLock::new(None),
        buttons: RwLock::new(config::load_buttons()),
        session,
        input: Input::spawn(),
        limiter: Default::default(),
        token_epoch: tokio::sync::watch::channel(0).0,
        owner: tokio::sync::watch::channel(0).0,
        next_conn_id: std::sync::atomic::AtomicU64::new(1),
    });

    spawn_background(st.clone());

    let api = Router::new()
        .route("/ws", get(ws::handler))
        .route("/api/ping", get(ping))
        .route("/api/art", get(art))
        .route("/api/rotate-token", post(rotate_token))
        .route("/api/password", post(login::set_password))
        .layer(middleware::from_fn_with_state(st.clone(), auth::require_token));

    let public_api = Router::new()
        .route("/pair", get(pair::page))
        .route("/api/auth-info", get(login::info))
        .route("/api/login", post(login::login));

    let app = Router::new().merge(api).merge(public_api).fallback(static_file).with_state(st.clone());

    let addr: SocketAddr = format!("{}:{}", cfg.bind, cfg.port).parse().context("bad bind address")?;
    let listener = tokio::net::TcpListener::bind(addr).await.with_context(|| format!("binding {addr}"))?;
    tracing::info!("listening on http://{addr}");
    print_pairing(&cfg, std::io::IsTerminal::is_terminal(&std::io::stdout()));
    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(shutdown())
        .await?;
    Ok(())
}

async fn shutdown() {
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).unwrap();
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {},
            _ = term.recv() => {},
        }
    }
    #[cfg(windows)]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

fn spawn_background(st: Shared) {
    // Audio: event-driven through `pactl subscribe`.
    let s = st.clone();
    tokio::spawn(async move {
        audio::watch(|| {
            let s = s.clone();
            async move { s.refresh_audio().await }
        })
        .await
    });

    // Media: poll every second while a phone is connected (also on poke).
    let s = st.clone();
    tokio::spawn(async move {
        loop {
            if s.has_clients() {
                s.refresh_media().await;
            }
            let wait = if s.has_clients() { 1000 } else { 3000 };
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(wait)) => {},
                _ = s.media_poke.notified() => tokio::time::sleep(Duration::from_millis(150)).await,
            }
        }
    });

    // Stats every 2s while a phone is connected.
    let s = st.clone();
    tokio::spawn(async move {
        let mut reader = StatsReader::new();
        loop {
            if s.has_clients() {
                let stats = reader.read();
                *s.stats.write().await = Some(stats.clone());
                s.broadcast(&ServerMsg::Stats(stats));
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    });

    // Brightness once at startup (ddcutil is slow).
    tokio::spawn(async move { st.refresh_brightness().await });
}

async fn ping(State(st): State<Shared>) -> Json<serde_json::Value> {
    let _ = st;
    Json(serde_json::json!({
        "ok": true,
        "hostname": sysinfo::System::host_name().ok(),
        "version": env!("CARGO_PKG_VERSION"),
    }))
}

async fn rotate_token(State(st): State<Shared>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let cfg = Config::update(|c| {
        c.token = config::new_token()?;
        Ok(())
    })
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let token = cfg.token.clone();
    st.replace_config(cfg).await;
    Ok(Json(serde_json::json!({ "token": token })))
}

/// Serves the local cover-art file that a player is currently advertising (and nothing else).
async fn art(State(st): State<Shared>, Query(q): Query<HashMap<String, String>>) -> Response {
    let (Some(p), Some(k)) = (q.get("p"), q.get("k")) else { return StatusCode::BAD_REQUEST.into_response() };
    let allowed = st.media.read().await.players.iter().any(|pl| &pl.id == p && pl.art_file.as_ref() == Some(k));
    if !allowed {
        return StatusCode::NOT_FOUND.into_response();
    }
    let mime = mime_guess::from_path(k).first_or(mime_guess::mime::IMAGE_JPEG);
    // Chromium writes art without an extension; only refuse obviously non-image types.
    if mime.type_() != "image" && !mime.essence_str().starts_with("application/octet") {
        return StatusCode::NOT_FOUND.into_response();
    }
    match tokio::fs::read(k).await {
        Ok(bytes) if bytes.len() < 20 << 20 => (
            [(header::CONTENT_TYPE, if mime.type_() == "image" { mime.essence_str().to_string() } else { "image/jpeg".into() }),
             (header::CACHE_CONTROL, "private, max-age=3600".into())],
            bytes,
        ).into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn static_file(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    let (file, path) = match Assets::get(path) {
        Some(f) => (f, path),
        // SPA fallback, but real 404 for missing asset files.
        None if !path.contains('.') => match Assets::get("index.html") {
            Some(f) => (f, "index.html"),
            None => return (StatusCode::NOT_FOUND, "web app not built").into_response(),
        },
        None => return StatusCode::NOT_FOUND.into_response(),
    };
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    let cache = if path.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
    Response::builder()
        .header(header::CONTENT_TYPE, mime.as_ref())
        .header(header::CACHE_CONTROL, cache)
        .body(Body::from(file.data.into_owned()))
        .unwrap()
}

fn lan_ip() -> Option<std::net::IpAddr> {
    // No packet is sent; this only asks the kernel which interface would be used.
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("1.1.1.1:80").ok()?;
    s.local_addr().ok().map(|a| a.ip())
}

fn tailscale_name() -> Option<String> {
    let out = std::process::Command::new("tailscale").args(["status", "--json"]).output().ok()?;
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let dns = v.get("Self")?.get("DNSName")?.as_str()?.trim_end_matches('.');
    (!dns.is_empty()).then(|| dns.to_string())
}

fn print_pairing(cfg: &Config, show_secret: bool) {
    let lan = lan_ip().map(|ip| format!("http://{ip}:{}", cfg.port));
    let ts = tailscale_name().map(|n| format!("https://{n}"));
    println!();
    println!("  Pocketdeck is running on port {}", cfg.port);
    if let Some(u) = &lan { println!("  Same Wi-Fi: {u}"); }
    if let Some(u) = &ts {
        let serving = std::process::Command::new("tailscale").args(["serve", "status"]).output()
            .map(|o| String::from_utf8_lossy(&o.stdout).contains(&format!(":{}", cfg.port)))
            .unwrap_or(false);
        if serving {
            println!("  Tailscale:  {u}");
        } else {
            println!("  Tailscale:  {u}   (run first: tailscale serve --bg {})", cfg.port);
        }
    }
    if !show_secret {
        println!("  Open http://localhost:{}/pair on this PC, or run `pocketdeck pair`, to show the pairing QR code.", cfg.port);
        return;
    }
    for (label, base) in [("Same Wi-Fi", &lan), ("Tailscale", &ts)] {
        let Some(base) = base else { continue };
        let url = format!("{base}/?t={}", cfg.token);
        println!("\n  Scan with your phone camera ({label}):\n");
        if let Ok(code) = qrcode::QrCode::new(url.as_bytes()) {
            let img = code.render::<qrcode::render::unicode::Dense1x2>()
                .dark_color(qrcode::render::unicode::Dense1x2::Light)
                .light_color(qrcode::render::unicode::Dense1x2::Dark)
                .quiet_zone(true)
                .build();
            for line in img.lines() { println!("    {line}"); }
        }
        println!("\n  or open: {url}");
    }
    println!();
}
