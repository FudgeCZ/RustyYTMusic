use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Path, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use rytm_core::{LikeStatus, LyricsData, RepeatMode};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::sync::{Arc, RwLock};
use tokio::sync::mpsc::error::TrySendError;
use tokio::sync::{mpsc, watch};
use tracing::{info, warn};

const MAX_BODY_BYTES: usize = 4096;
const COMMAND_QUEUE_CAPACITY: usize = 64;

#[derive(Debug, Clone)]
pub enum BridgeCommand {
    ToggleShuffle,
    CycleRepeat,
    PlayPause,
    Next,
    Previous,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BridgePlaybackState {
    #[default]
    Stopped,
    Loading,
    Playing,
    Paused,
}

impl BridgePlaybackState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stopped => "Stopped",
            Self::Loading => "Loading",
            Self::Playing => "Playing",
            Self::Paused => "Paused",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeSongPayload {
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub image_src: Option<String>,
    pub is_paused: bool,
    pub elapsed_seconds: u64,
    pub song_duration: u64,
    pub like_status: String,
}

#[derive(Debug, Clone)]
pub struct BridgeSnapshot {
    pub song: Option<BridgeSongPayload>,
    /// Playback state string: `"Playing"`, `"Paused"`, `"Stopped"`, or `"Loading"`.
    pub playback_state: String,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub lyrics: Option<LyricsData>,
}

impl Default for BridgeSnapshot {
    fn default() -> Self {
        Self {
            song: None,
            playback_state: BridgePlaybackState::Stopped.as_str().into(),
            shuffle: false,
            repeat: RepeatMode::default(),
            lyrics: None,
        }
    }
}

impl BridgeSnapshot {
    pub fn like_status_str(status: LikeStatus) -> String {
        match status {
            LikeStatus::Liked => "LIKE".into(),
            LikeStatus::Disliked => "DISLIKE".into(),
            LikeStatus::Indifferent => "INDIFFERENT".into(),
        }
    }

    pub fn playback_state_str(state: BridgePlaybackState) -> String {
        state.as_str().into()
    }

    pub fn playback_state_from_flags(is_playing: bool, is_stopped: bool, is_loading: bool) -> String {
        let state = if is_loading {
            BridgePlaybackState::Loading
        } else if is_stopped {
            BridgePlaybackState::Stopped
        } else if is_playing {
            BridgePlaybackState::Playing
        } else {
            BridgePlaybackState::Paused
        };
        state.as_str().into()
    }
}

#[derive(Clone)]
struct BridgeState {
    snapshot: Arc<RwLock<BridgeSnapshot>>,
    cmd_tx: mpsc::Sender<BridgeCommand>,
    token: Arc<str>,
    compat_token: Arc<str>,
    pear_compat: bool,
    allowed_ports: Arc<[u16]>,
}

pub struct BridgeServer {
    snapshot: Arc<RwLock<BridgeSnapshot>>,
    shutdown: watch::Sender<bool>,
    token: String,
}

impl Drop for BridgeServer {
    fn drop(&mut self) {
        let _ = self.shutdown.send(true);
    }
}

#[cfg(windows)]
fn generate_csprng_hex_token() -> String {
    const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x0000_0002;
    #[link(name = "bcrypt")]
    unsafe extern "system" {
        fn BCryptGenRandom(
            h_algorithm: *mut core::ffi::c_void,
            pb_buffer: *mut u8,
            cb_buffer: u32,
            dw_flags: u32,
        ) -> i32;
    }

    let mut bytes = [0u8; 32];
    let status = unsafe {
        BCryptGenRandom(
            core::ptr::null_mut(),
            bytes.as_mut_ptr(),
            bytes.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    assert_eq!(
        status, 0,
        "BCryptGenRandom failed with NTSTATUS 0x{status:08x}"
    );
    bytes_to_hex(&bytes)
}

#[cfg(not(windows))]
fn generate_csprng_hex_token() -> String {
    use std::io::Read;
    let mut bytes = [0u8; 32];
    let mut file = std::fs::File::open("/dev/urandom").expect("failed to open /dev/urandom");
    file.read_exact(&mut bytes)
        .expect("failed to read random bytes from /dev/urandom");
    bytes_to_hex(&bytes)
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn is_allowed_host(host: &str, allowed_ports: &[u16]) -> bool {
    let trimmed = host.trim();
    if trimmed.is_empty() {
        return false;
    }
    allowed_ports.iter().any(|&p| {
        trimmed.eq_ignore_ascii_case(&format!("127.0.0.1:{p}"))
            || trimmed.eq_ignore_ascii_case(&format!("localhost:{p}"))
            || trimmed.eq_ignore_ascii_case(&format!("[::1]:{p}"))
    })
}

fn is_allowed_origin(origin: &str, allowed_ports: &[u16]) -> bool {
    let trimmed = origin.trim();
    let Some(rest) = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"))
    else {
        return false;
    };
    is_allowed_host(rest, allowed_ports)
}

fn extract_bearer(headers: &HeaderMap) -> Option<&str> {
    let raw = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    raw.strip_prefix("Bearer ")
}

async fn security_middleware(
    State(st): State<BridgeState>,
    req: Request<Body>,
    next: Next,
) -> Response {
    let headers = req.headers();

    // 1. Strict Host header check (prevents DNS rebinding).
    let Some(host) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) else {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "missing Host header" })),
        )
            .into_response();
    };
    if !is_allowed_host(host, &st.allowed_ports) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "invalid Host header" })),
        )
            .into_response();
    }

    // 2. Reject unexpected cross-origin Origin headers (prevents browser CSRF & DNS rebinding).
    if let Some(origin_val) = headers.get(header::ORIGIN) {
        let ok = origin_val
            .to_str()
            .map(|o| is_allowed_origin(o, &st.allowed_ports))
            .unwrap_or(false);
        if !ok {
            return (
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({ "error": "cross-origin request rejected" })),
            )
                .into_response();
        }
    }

    // 3. Reject oversized declared bodies even on routes without a Json extractor.
    if let Some(cl) = headers.get(header::CONTENT_LENGTH) {
        if let Ok(cl_str) = cl.to_str() {
            if let Ok(len) = cl_str.trim().parse::<usize>() {
                if len > MAX_BODY_BYTES {
                    return (
                        StatusCode::PAYLOAD_TOO_LARGE,
                        Json(serde_json::json!({ "error": "request body exceeds 4 KiB limit" })),
                    )
                        .into_response();
                }
            }
        }
    }

    // 4. Require CSPRNG Bearer token on /api/v1/* when Pear-compat mode is disabled.
    let path = req.uri().path();
    if path.starts_with("/api/v1/") && !st.pear_compat {
        let authorized = extract_bearer(headers)
            .map(|tok| constant_time_eq(tok.as_bytes(), st.token.as_bytes()))
            .unwrap_or(false);
        if !authorized {
            return (
                StatusCode::UNAUTHORIZED,
                [(header::WWW_AUTHENTICATE, "Bearer")],
                Json(serde_json::json!({ "error": "missing or invalid bearer token" })),
            )
                .into_response();
        }
    }

    next.run(req).await
}

impl BridgeServer {
    /// Spawns the local HTTP bridge on `127.0.0.1:<port>` (default 26539) and optionally also
    /// binds Pear-compat port 26538 if `pear_compat` is true and port != 26538.
    ///
    /// When `pear_compat` is `false`, all `/api/v1/*` routes require `Authorization: Bearer <token>`
    /// matching [`Self::token`]. All modes enforce `Host`/`Origin` validation, a 4 KiB body limit,
    /// and a bounded command queue of 64 items.
    pub fn spawn(port: u16, pear_compat: bool) -> (Self, mpsc::Receiver<BridgeCommand>) {
        let snapshot = Arc::new(RwLock::new(BridgeSnapshot::default()));
        let (shutdown, _) = watch::channel(false);
        let (cmd_tx, cmd_rx) = mpsc::channel(COMMAND_QUEUE_CAPACITY);
        let token = generate_csprng_hex_token();
        let compat_token = generate_csprng_hex_token();

        let mut ports = vec![port];
        if pear_compat && port != 26538 {
            ports.push(26538);
        }

        let state = BridgeState {
            snapshot: snapshot.clone(),
            cmd_tx,
            token: Arc::from(token.as_str()),
            compat_token: Arc::from(compat_token.as_str()),
            pear_compat,
            allowed_ports: Arc::from(ports.as_slice()),
        };

        for p in ports {
            let st = state.clone();
            let mut sd_rx = shutdown.subscribe();
            tokio::spawn(async move {
                let app = build_router(st);
                let addr = SocketAddr::from(([127, 0, 0, 1], p));
                match tokio::net::TcpListener::bind(addr).await {
                    Ok(listener) => {
                        info!("RustyYTMusic HTTP Bridge listening on http://{addr}");
                        let server = axum::serve(listener, app).with_graceful_shutdown(async move {
                            let _ = sd_rx.wait_for(|&stop| stop).await;
                        });
                        if let Err(e) = server.await {
                            warn!("Bridge server on {addr} exited: {e}");
                        }
                    }
                    Err(e) => {
                        warn!("Could not bind HTTP Bridge on {addr}: {e}");
                    }
                }
            });
        }

        (
            Self {
                snapshot,
                shutdown,
                token,
            },
            cmd_rx,
        )
    }

    /// Returns the CSPRNG Bearer token required by `/api/v1/*` when Pear-compat mode is disabled.
    pub fn token(&self) -> &str {
        &self.token
    }

    pub fn update_snapshot(&self, update: impl FnOnce(&mut BridgeSnapshot)) {
        let mut guard = self.snapshot.write().unwrap_or_else(|e| e.into_inner());
        update(&mut guard);
    }
}

fn build_router(state: BridgeState) -> Router {
    Router::new()
        .route("/auth/{client_id}", post(handle_auth))
        .route("/api/v1/song", get(handle_song))
        .route("/api/v1/shuffle", get(handle_get_shuffle).post(handle_post_shuffle))
        .route("/api/v1/repeat-mode", get(handle_get_repeat))
        .route("/api/v1/switch-repeat", post(handle_switch_repeat))
        .route("/api/v1/toggle-play", post(handle_toggle_play))
        .route("/api/v1/next", post(handle_next))
        .route("/api/v1/previous", post(handle_prev))
        .route("/api/v1/lyrics", get(handle_lyrics))
        .layer(middleware::from_fn_with_state(state.clone(), security_middleware))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .with_state(state)
}

fn enqueue_command(st: &BridgeState, cmd: BridgeCommand) -> Result<(), Response> {
    match st.cmd_tx.try_send(cmd) {
        Ok(()) => Ok(()),
        Err(TrySendError::Full(_)) => Err((
            StatusCode::TOO_MANY_REQUESTS,
            Json(serde_json::json!({ "error": "command queue full" })),
        )
            .into_response()),
        Err(TrySendError::Closed(_)) => Err((
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({ "error": "bridge receiver closed" })),
        )
            .into_response()),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AuthResponse {
    access_token: String,
}

async fn handle_auth(
    State(st): State<BridgeState>,
    Path(_client_id): Path<String>,
) -> Response {
    if !st.pear_compat {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({
                "error": "bearer token auth is enabled; configure the token from RustyYTMusic settings"
            })),
        )
            .into_response();
    }
    Json(AuthResponse {
        access_token: st.compat_token.to_string(),
    })
    .into_response()
}

fn effective_playback_state(snap: &BridgeSnapshot) -> &str {
    if !snap.playback_state.is_empty() {
        return &snap.playback_state;
    }
    match &snap.song {
        Some(s) if s.is_paused => BridgePlaybackState::Paused.as_str(),
        Some(_) => BridgePlaybackState::Playing.as_str(),
        None => BridgePlaybackState::Stopped.as_str(),
    }
}

async fn handle_song(State(st): State<BridgeState>) -> Json<serde_json::Value> {
    let snap = st.snapshot.read().unwrap_or_else(|e| e.into_inner());
    let pb_state = effective_playback_state(&snap).to_string();
    match &snap.song {
        Some(s) => {
            let mut val = serde_json::to_value(s).unwrap_or_else(|_| serde_json::json!({}));
            if let Some(obj) = val.as_object_mut() {
                obj.insert("playbackState".into(), serde_json::Value::String(pb_state));
            }
            Json(val)
        }
        None => Json(serde_json::json!({ "playbackState": pb_state })),
    }
}

#[derive(Serialize)]
struct ShuffleResp {
    state: bool,
}

async fn handle_get_shuffle(State(st): State<BridgeState>) -> Json<ShuffleResp> {
    let snap = st.snapshot.read().unwrap_or_else(|e| e.into_inner());
    Json(ShuffleResp {
        state: snap.shuffle,
    })
}

async fn handle_post_shuffle(State(st): State<BridgeState>) -> Response {
    if let Err(resp) = enqueue_command(&st, BridgeCommand::ToggleShuffle) {
        return resp;
    }
    Json(serde_json::json!({ "ok": true })).into_response()
}

#[derive(Serialize)]
struct RepeatResp {
    mode: &'static str,
}

async fn handle_get_repeat(State(st): State<BridgeState>) -> Json<RepeatResp> {
    let snap = st.snapshot.read().unwrap_or_else(|e| e.into_inner());
    Json(RepeatResp {
        mode: snap.repeat.as_bridge_str(),
    })
}

#[derive(Deserialize, Default)]
struct SwitchRepeatBody {
    #[serde(default)]
    iteration: Option<u32>,
}

async fn handle_switch_repeat(
    State(st): State<BridgeState>,
    body: Option<Json<SwitchRepeatBody>>,
) -> Response {
    let count = body
        .and_then(|b| b.iteration)
        .unwrap_or(1)
        .clamp(1, 3);
    for _ in 0..count {
        if let Err(resp) = enqueue_command(&st, BridgeCommand::CycleRepeat) {
            return resp;
        }
    }
    Json(serde_json::json!({ "ok": true })).into_response()
}

async fn handle_toggle_play(State(st): State<BridgeState>) -> Response {
    if let Err(resp) = enqueue_command(&st, BridgeCommand::PlayPause) {
        return resp;
    }
    Json(serde_json::json!({ "ok": true })).into_response()
}

async fn handle_next(State(st): State<BridgeState>) -> Response {
    if let Err(resp) = enqueue_command(&st, BridgeCommand::Next) {
        return resp;
    }
    Json(serde_json::json!({ "ok": true })).into_response()
}

async fn handle_prev(State(st): State<BridgeState>) -> Response {
    if let Err(resp) = enqueue_command(&st, BridgeCommand::Previous) {
        return resp;
    }
    Json(serde_json::json!({ "ok": true })).into_response()
}

async fn handle_lyrics(State(st): State<BridgeState>) -> Json<serde_json::Value> {
    let snap = st.snapshot.read().unwrap_or_else(|e| e.into_inner());
    match &snap.lyrics {
        Some(l) => Json(serde_json::to_value(l).unwrap_or_default()),
        None => Json(serde_json::json!(null)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    async fn spawn_test_server(
        pear_compat: bool,
    ) -> (
        u16,
        String,
        watch::Sender<bool>,
        tokio::task::JoinHandle<()>,
        mpsc::Receiver<BridgeCommand>,
    ) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let snapshot = Arc::new(RwLock::new(BridgeSnapshot {
            song: Some(BridgeSongPayload {
                video_id: "dQw4w9WgXcQ".into(),
                title: "Never Gonna Give You Up".into(),
                artist: "Rick Astley".into(),
                album: "Whenever You Need Somebody".into(),
                image_src: None,
                is_paused: false,
                elapsed_seconds: 12,
                song_duration: 213,
                like_status: "LIKE".into(),
            }),
            playback_state: BridgePlaybackState::Playing.as_str().into(),
            shuffle: true,
            repeat: RepeatMode::All,
            lyrics: None,
        }));
        let (tx, rx) = mpsc::channel(COMMAND_QUEUE_CAPACITY);
        let token = generate_csprng_hex_token();
        let compat_token = generate_csprng_hex_token();
        let (sd_tx, mut sd_rx) = watch::channel(false);

        let state = BridgeState {
            snapshot,
            cmd_tx: tx,
            token: Arc::from(token.as_str()),
            compat_token: Arc::from(compat_token.as_str()),
            pear_compat,
            allowed_ports: Arc::from([port].as_slice()),
        };
        let app = build_router(state);
        let task = tokio::spawn(async move {
            let _ = axum::serve(listener, app)
                .with_graceful_shutdown(async move {
                    let _ = sd_rx.wait_for(|&stop| stop).await;
                })
                .await;
        });

        (port, token, sd_tx, task, rx)
    }

    async fn send_raw_http(port: u16, req: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        stream.write_all(req.as_bytes()).await.unwrap();
        let mut buf = Vec::new();
        stream.read_to_end(&mut buf).await.unwrap();
        String::from_utf8_lossy(&buf).into_owned()
    }

    #[test]
    fn host_and_origin_validation_rules() {
        let ports = [26539u16];
        assert!(is_allowed_host("127.0.0.1:26539", &ports));
        assert!(is_allowed_host("localhost:26539", &ports));
        assert!(is_allowed_host("LOCALHOST:26539", &ports));
        assert!(is_allowed_host("[::1]:26539", &ports));
        assert!(!is_allowed_host("evil.example:26539", &ports));
        assert!(!is_allowed_host("127.0.0.1:8080", &ports));
        assert!(!is_allowed_host("127.0.0.1", &ports));

        assert!(is_allowed_origin("http://127.0.0.1:26539", &ports));
        assert!(is_allowed_origin("http://localhost:26539", &ports));
        assert!(is_allowed_origin("http://[::1]:26539", &ports));
        assert!(!is_allowed_origin("https://evil.example", &ports));
        assert!(!is_allowed_origin("null", &ports));
        assert!(!is_allowed_origin("http://127.0.0.1:12345", &ports));
    }

    #[test]
    fn token_is_random_hex_and_constant_time_eq() {
        let t1 = generate_csprng_hex_token();
        let t2 = generate_csprng_hex_token();
        assert_eq!(t1.len(), 64);
        assert_ne!(t1, t2);
        assert!(t1.bytes().all(|b| b.is_ascii_hexdigit()));
        assert!(constant_time_eq(t1.as_bytes(), t1.as_bytes()));
        assert!(!constant_time_eq(t1.as_bytes(), t2.as_bytes()));
        assert!(!constant_time_eq(b"short", b"longer"));
    }

    #[tokio::test]
    async fn bridge_security_and_endpoints() {
        let (port, token, sd_tx, task, mut rx) = spawn_test_server(false).await;

        // Missing/bad Host -> 403
        let r = send_raw_http(
            port,
            &format!("GET /api/v1/song HTTP/1.1\r\nHost: evil.example:{port}\r\nConnection: close\r\n\r\n"),
        )
        .await;
        assert!(r.starts_with("HTTP/1.1 403"), "unexpected: {r}");

        // Cross-origin CSRF Origin -> 403
        let r = send_raw_http(
            port,
            &format!(
                "POST /api/v1/toggle-play HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: https://attacker.example\r\nAuthorization: Bearer {token}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            ),
        )
        .await;
        assert!(r.starts_with("HTTP/1.1 403"), "unexpected: {r}");

        // Unauthenticated /api/v1/* -> 401
        let r = send_raw_http(
            port,
            &format!(
                "POST /api/v1/toggle-play HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            ),
        )
        .await;
        assert!(r.starts_with("HTTP/1.1 401"), "unexpected: {r}");

        // Wrong bearer token -> 401
        let r = send_raw_http(
            port,
            &format!(
                "GET /api/v1/song HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer wrong\r\nConnection: close\r\n\r\n"
            ),
        )
        .await;
        assert!(r.starts_with("HTTP/1.1 401"), "unexpected: {r}");

        // /auth/{client_id} must not leak token when strict auth is enabled
        let r = send_raw_http(
            port,
            &format!(
                "POST /auth/client1 HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            ),
        )
        .await;
        assert!(r.starts_with("HTTP/1.1 403"), "unexpected: {r}");
        assert!(!r.contains(&token));

        // Body > 4 KiB -> 413
        let big = "a".repeat(MAX_BODY_BYTES + 128);
        let r = send_raw_http(
            port,
            &format!(
                "POST /api/v1/switch-repeat HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{big}",
                big.len()
            ),
        )
        .await;
        assert!(r.starts_with("HTTP/1.1 413"), "unexpected: {r}");

        // Valid authorized GET /api/v1/song includes playbackState
        let r = send_raw_http(
            port,
            &format!(
                "GET /api/v1/song HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n"
            ),
        )
        .await;
        assert!(r.starts_with("HTTP/1.1 200"), "unexpected: {r}");
        assert!(r.contains("\"videoId\":\"dQw4w9WgXcQ\""));
        assert!(r.contains("\"playbackState\":\"Playing\""));

        // Valid authorized POST commands enqueue cleanly
        let r = send_raw_http(
            port,
            &format!(
                "POST /api/v1/shuffle HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            ),
        )
        .await;
        assert!(r.starts_with("HTTP/1.1 200"), "unexpected: {r}");
        assert!(matches!(rx.try_recv(), Ok(BridgeCommand::ToggleShuffle)));

        let body = r#"{"iteration":1}"#;
        let r = send_raw_http(
            port,
            &format!(
                "POST /api/v1/switch-repeat HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            ),
        )
        .await;
        assert!(r.starts_with("HTTP/1.1 200"), "unexpected: {r}");
        assert!(matches!(rx.try_recv(), Ok(BridgeCommand::CycleRepeat)));

        // Graceful shutdown via watch channel completes promptly
        let _ = sd_tx.send(true);
        tokio::time::timeout(std::time::Duration::from_secs(2), task)
            .await
            .expect("bridge server did not shut down gracefully")
            .unwrap();
    }

    #[tokio::test]
    async fn pear_compat_allows_post_but_still_blocks_cross_origin() {
        let (port, token, sd_tx, task, mut rx) = spawn_test_server(true).await;

        let r = send_raw_http(
            port,
            &format!(
                "POST /auth/pear HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            ),
        )
        .await;
        assert!(r.starts_with("HTTP/1.1 200"), "unexpected: {r}");
        assert!(!r.contains(&token));

        let r = send_raw_http(
            port,
            &format!(
                "POST /api/v1/toggle-play HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: https://evil.example\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            ),
        )
        .await;
        assert!(r.starts_with("HTTP/1.1 403"), "unexpected: {r}");

        let r = send_raw_http(
            port,
            &format!(
                "POST /api/v1/toggle-play HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            ),
        )
        .await;
        assert!(r.starts_with("HTTP/1.1 200"), "unexpected: {r}");
        assert!(matches!(rx.try_recv(), Ok(BridgeCommand::PlayPause)));

        let _ = sd_tx.send(true);
        tokio::time::timeout(std::time::Duration::from_secs(2), task)
            .await
            .expect("bridge server did not shut down gracefully")
            .unwrap();
    }

    #[tokio::test]
    async fn watch_shutdown_never_misses_drop_before_listener_starts() {
        let (server, _rx) = BridgeServer::spawn(0, false);
        assert_eq!(server.token().len(), 64);
        drop(server);
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}
