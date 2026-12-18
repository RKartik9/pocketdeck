//! Password login: trades the password for the access token, with lockout on repeated failures.
use crate::config::{self, Config};
use crate::state::Shared;
use axum::{
    Json,
    extract::{ConnectInfo, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::json;
use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    sync::Mutex,
    time::{Duration, Instant},
};

const FREE_TRIES: u32 = 5;

#[derive(Default)]
pub struct Limiter {
    map: Mutex<HashMap<IpAddr, (u32, Instant)>>,
    /// Only one Argon2 check at a time (each uses ~19 MiB and some CPU).
    pub verify_lock: tokio::sync::Mutex<()>,
}

impl Limiter {
    /// Seconds left before this address may try again.
    fn locked_for(&self, ip: IpAddr) -> Option<u64> {
        let map = self.map.lock().unwrap();
        let (fails, until) = map.get(&ip)?;
        (*fails >= FREE_TRIES && *until > Instant::now()).then(|| (*until - Instant::now()).as_secs() + 1)
    }
    fn fail(&self, ip: IpAddr) -> Option<u64> {
        let mut map = self.map.lock().unwrap();
        let e = map.entry(ip).or_insert((0, Instant::now()));
        e.0 += 1;
        if e.0 >= FREE_TRIES {
            // 30s, 60s, 120s ... up to 1 hour.
            let secs = (30u64 << (e.0 - FREE_TRIES).min(7)).min(3600);
            e.1 = Instant::now() + Duration::from_secs(secs);
            return Some(secs);
        }
        None
    }
    fn success(&self, ip: IpAddr) {
        self.map.lock().unwrap().remove(&ip);
    }
}

fn password_hash() -> Option<String> {
    // Read from disk so `pocketdeck set-password` takes effect without a restart.
    Config::load_or_create().ok()?.password_hash
}

pub async fn info() -> Json<serde_json::Value> {
    Json(json!({ "password": password_hash().is_some() }))
}

#[derive(Deserialize)]
pub struct LoginReq {
    password: String,
}

pub async fn login(State(st): State<Shared>, ConnectInfo(addr): ConnectInfo<SocketAddr>, Json(req): Json<LoginReq>) -> Response {
    let ip = addr.ip();
    if let Some(wait) = st.limiter.locked_for(ip) {
        return (StatusCode::TOO_MANY_REQUESTS, Json(json!({ "error": "too many attempts", "retry_after": wait }))).into_response();
    }
    let Some(hash) = password_hash() else {
        return (StatusCode::FORBIDDEN, Json(json!({ "error": "password login is not enabled" }))).into_response();
    };
    let ok = {
        let _guard = st.limiter.verify_lock.lock().await;
        let pw = req.password;
        tokio::task::spawn_blocking(move || config::verify_password(&pw, &hash)).await.unwrap_or(false)
    };
    if ok {
        st.limiter.success(ip);
        tracing::info!("password login from {ip}");
        let token = st.cfg.read().await.token.clone();
        return Json(json!({ "token": token })).into_response();
    }
    tracing::warn!("failed password login from {ip}");
    // Small fixed delay on every failure.
    tokio::time::sleep(Duration::from_millis(400)).await;
    match st.limiter.fail(ip) {
        Some(wait) => (StatusCode::TOO_MANY_REQUESTS, Json(json!({ "error": "too many attempts", "retry_after": wait }))).into_response(),
        None => (StatusCode::UNAUTHORIZED, Json(json!({ "error": "wrong password" }))).into_response(),
    }
}

#[derive(Deserialize)]
pub struct SetPasswordReq {
    /// None or empty = turn password login off.
    password: Option<String>,
}

/// Authenticated. Setting or removing the password also makes a new token, so every other
/// device is logged out; the caller receives the new token.
pub async fn set_password(State(st): State<Shared>, Json(req): Json<SetPasswordReq>) -> Response {
    let pw = req.password.filter(|p| !p.is_empty());
    let hash = match pw {
        Some(p) => match tokio::task::spawn_blocking(move || config::hash_password(&p)).await {
            Ok(Ok(h)) => Some(h),
            Ok(Err(e)) => return (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
            Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        },
        None => None,
    };
    let res = Config::update(|c| {
        c.password_hash = hash;
        c.token = config::new_token()?;
        Ok(())
    });
    match res {
        Ok(cfg) => {
            let token = cfg.token.clone();
            st.replace_config(cfg).await;
            Json(json!({ "token": token })).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}
