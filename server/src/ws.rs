//! WebSocket: one connection per phone. JSON messages tagged by "type".
use crate::config::{self, DeckButton};
use crate::modules::{actions, audio, input::{InputCmd, parse_button, parse_combo}, media, screen, system};
use crate::state::{ServerMsg, Shared};
use anyhow::{Result, anyhow, bail};
use axum::{
    extract::{State, WebSocketUpgrade, ws::{Message, WebSocket}},
    response::Response,
};
use futures::{SinkExt, StreamExt};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMsg {
    // audio
    VolumeSet { value: u32 },
    VolumeMute { mute: Option<bool> },
    MicMute,
    SinkSet { name: String },
    AppVolumeSet { index: u32, value: u32 },
    AppMute { index: u32, mute: bool },
    // media
    Media { action: String },
    MediaSeek { position_us: i64 },
    MediaSelect { player: String },
    // input
    MouseMove { dx: f64, dy: f64 },
    MouseClick { button: String, #[serde(default)] count: Option<u8> },
    MouseDown { button: String },
    MouseUp { button: String },
    Scroll { dx: i32, dy: i32 },
    TypeText { text: String },
    Key { keys: String },
    // screen view (handled per connection, in `client`)
    ScreenStart { #[serde(default)] max_width: Option<u32>, #[serde(default)] quality: Option<u8>, #[serde(default)] fps: Option<u32>, #[serde(default)] monitor: Option<usize> },
    ScreenStop,
    /// The phone has shown the last frame: send the next one.
    ScreenAck,
    /// Move the pointer to a point given as fractions (0..1) of the screen picture.
    MouseMoveTo { x: f64, y: f64 },
    // deck
    RunButton { id: String },
    SaveButtons { buttons: Vec<DeckButton> },
    ResetButtons,
    // system
    Power { action: String },
    BrightnessSet { value: u32 },
    Refresh,
}

pub async fn handler(ws: WebSocketUpgrade, State(st): State<Shared>) -> Response {
    ws.max_message_size(1 << 20).on_upgrade(move |socket| client(socket, st))
}

fn json(msg: &ServerMsg) -> Message {
    Message::Text(serde_json::to_string(msg).unwrap_or_default().into())
}

async fn client(socket: WebSocket, st: Shared) {
    let token_at_connect = st.cfg.read().await.token.clone();
    let mut rx = st.tx.subscribe();
    let mut epoch = st.token_epoch.subscribe();
    // Only one phone at a time: claim ownership; any previous connection is told to leave.
    let my_id = st.next_conn_id.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    st.owner.send_replace(my_id);
    let mut owner = st.owner.subscribe();
    owner.mark_unchanged();
    tracing::info!("phone connected (connection {my_id})");
    let (mut sink, mut stream) = socket.split();

    // Initial snapshot.
    let mut initial = vec![
        ServerMsg::Hello {
            hostname: sysinfo::System::host_name().ok().unwrap_or_else(|| "PC".into()),
            version: env!("CARGO_PKG_VERSION").into(),
            screen: st.cfg.read().await.screen,
        },
        ServerMsg::Buttons { buttons: st.buttons.read().await.clone() },
        ServerMsg::Media(st.media.read().await.clone()),
        ServerMsg::Brightness { brightness: st.brightness.read().await.clone() },
    ];
    if let Some(a) = st.audio.read().await.clone() {
        initial.push(ServerMsg::Audio(a));
    }
    if let Some(s) = st.stats.read().await.clone() {
        initial.push(ServerMsg::Stats(s));
    }
    for m in &initial {
        if sink.send(json(m)).await.is_err() {
            return;
        }
    }
    st.media_poke.notify_one();

    // Per-client direct replies (errors) go through this channel.
    let (reply_tx, mut reply_rx) = tokio::sync::mpsc::unbounded_channel::<Message>();
    // Started on the first screen_start; stops with the connection.
    let mut screen: Option<screen::Session> = None;

    let send_task = tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = owner.changed() => {
                    if *owner.borrow_and_update() != my_id {
                        let _ = sink.send(json(&ServerMsg::Kicked)).await;
                        let _ = sink.send(Message::Close(None)).await;
                        break;
                    }
                }
                _ = epoch.changed() => {
                    // Token changed: this phone must log in again.
                    let _ = sink.send(Message::Close(None)).await;
                    break;
                }
                msg = rx.recv() => match msg {
                    Ok(text) => if sink.send(Message::Text(text.as_ref().into())).await.is_err() { break },
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                },
                msg = reply_rx.recv() => match msg {
                    Some(m) => {
                        let close = matches!(m, Message::Close(_));
                        if sink.send(m).await.is_err() || close { break }
                    }
                    None => break,
                },
            }
        }
    });

    while let Some(Ok(msg)) = stream.next().await {
        let Message::Text(text) = msg else {
            if matches!(msg, Message::Close(_)) { break }
            continue;
        };
        if *st.owner.borrow() != my_id {
            break;
        }
        // Token rotated while connected: drop this client.
        if st.cfg.read().await.token != token_at_connect {
            let _ = reply_tx.send(Message::Close(None));
            break;
        }
        let parsed: Result<ClientMsg, _> = serde_json::from_str(&text);
        let res = match parsed {
            Ok(ClientMsg::ScreenStart { max_width, quality, fps, monitor }) => {
                if st.cfg.read().await.screen {
                    let p = screen::Params {
                        max_width: max_width.unwrap_or(1280),
                        quality: quality.unwrap_or(65),
                        fps: fps.unwrap_or(8),
                        monitor,
                    };
                    screen.get_or_insert_with(|| screen::Session::spawn(reply_tx.clone())).start(p);
                    Ok(())
                } else {
                    Err(anyhow!("the screen view is turned off on this PC; run `pocketdeck screen on` there to allow it"))
                }
            }
            Ok(ClientMsg::ScreenStop) => {
                if let Some(s) = &screen { s.stop() }
                Ok(())
            }
            Ok(ClientMsg::ScreenAck) => {
                if let Some(s) = &screen { s.ack() }
                Ok(())
            }
            Ok(ClientMsg::MouseMoveTo { x, y }) => match screen.as_ref().map(|s| s.point(x, y)) {
                Some(Ok((x, y))) => {
                    st.input.send(InputCmd::MoveTo { x, y });
                    Ok(())
                }
                Some(Err(e)) => Err(e),
                None => Err(anyhow!("the screen view isn't open")),
            },
            Ok(m) => handle(&st, m).await,
            Err(e) => Err(anyhow!("bad message: {e}")),
        };
        if let Err(e) = res {
            tracing::warn!("{e:#}");
            let _ = reply_tx.send(json(&ServerMsg::Error { message: format!("{e:#}") }));
        }
    }
    drop(screen);
    drop(reply_tx);
    let _ = send_task.await;
}

async fn handle(st: &Shared, msg: ClientMsg) -> Result<()> {
    use ClientMsg::*;
    match msg {
        VolumeSet { value } => audio::set_volume(value).await?,
        VolumeMute { mute } => audio::set_mute(mute).await?,
        MicMute => audio::toggle_mic().await?,
        SinkSet { name } => audio::set_default_sink(&name).await?,
        AppVolumeSet { index, value } => audio::set_app_volume(index, value).await?,
        AppMute { index, mute } => audio::set_app_mute(index, mute).await?,

        Media { action } => actions::media_action(st, &action).await?,
        MediaSeek { position_us } => {
            let conn = st.session()?;
            let player = st.media.read().await.active_player().cloned().ok_or_else(|| anyhow!("no player"))?;
            media::set_position(conn, &player, position_us).await?;
            st.media_poke.notify_one();
        }
        MediaSelect { player } => {
            *st.preferred_player.write().await = Some(player);
            st.media_poke.notify_one();
        }

        MouseMove { dx, dy } => {
            let (dx, dy) = (dx.round() as i32, dy.round() as i32);
            if dx != 0 || dy != 0 {
                st.input.send(InputCmd::Move { dx: dx.clamp(-2000, 2000), dy: dy.clamp(-2000, 2000) });
            }
        }
        MouseClick { button, count } => st.input.send(InputCmd::Click { button: parse_button(&button), count: count.unwrap_or(1).min(3) }),
        MouseDown { button } => st.input.send(InputCmd::ButtonDown(parse_button(&button))),
        MouseUp { button } => st.input.send(InputCmd::ButtonUp(parse_button(&button))),
        Scroll { dx, dy } => st.input.send(InputCmd::Scroll { dx: dx.clamp(-50, 50), dy: dy.clamp(-50, 50) }),
        TypeText { text } => {
            if text.len() > 4000 { bail!("text too long") }
            st.input.send(InputCmd::Text(text));
        }
        Key { keys } => st.input.send(InputCmd::Combo(parse_combo(&keys)?)),
        ScreenStart { .. } | ScreenStop | ScreenAck | MouseMoveTo { .. } => {}

        RunButton { id } => {
            let action = st.buttons.read().await.iter().find(|b| b.id == id).map(|b| b.action.clone())
                .ok_or_else(|| anyhow!("no button {id}"))?;
            actions::run(st, &action).await?;
        }
        SaveButtons { buttons } => {
            if buttons.len() > 200 { bail!("too many buttons") }
            config::save_buttons(&buttons)?;
            *st.buttons.write().await = buttons.clone();
            st.broadcast(&ServerMsg::Buttons { buttons });
        }
        ResetButtons => {
            let buttons = config::default_buttons();
            config::save_buttons(&buttons)?;
            *st.buttons.write().await = buttons.clone();
            st.broadcast(&ServerMsg::Buttons { buttons });
        }

        Power { action } => match action.as_str() {
            "lock" => system::lock(st.session()?).await?,
            other => system::power(other).await?,
        },
        BrightnessSet { value } => {
            let method = st.brightness.read().await.as_ref().map(|b| b.method.clone()).ok_or_else(|| anyhow!("brightness control unavailable"))?;
            system::set_brightness(&method, value).await?;
            let b = system::Brightness { value: value.min(100), method };
            *st.brightness.write().await = Some(b.clone());
            st.broadcast(&ServerMsg::Brightness { brightness: Some(b) });
        }
        Refresh => {
            st.refresh_audio().await;
            st.refresh_media().await;
            st.refresh_brightness().await;
        }
    }
    Ok(())
}
