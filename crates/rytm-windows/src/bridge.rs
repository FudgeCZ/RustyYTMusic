use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use rytm_core::{LikeStatus, LyricsData, RepeatMode};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::sync::{Arc, RwLock};
use tokio::sync::{Notify, mpsc};
use tracing::{info, warn};

#[derive(Debug, Clone)]
pub enum BridgeCommand {
    ToggleShuffle,
    CycleRepeat,
    PlayPause,
    Next,
    Previous,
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

#[derive(Debug, Clone, Default)]
pub struct BridgeSnapshot {
    pub song: Option<BridgeSongPayload>,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub lyrics: Option<LyricsData>,
}

impl BridgeSnapshot {
    pub fn like_status_str(status: LikeStatus) -> String {
        match status {
            LikeStatus::Liked => "LIKE".into(),
            LikeStatus::Disliked => "DISLIKE".into(),
            LikeStatus::Indifferent => "INDIFFERENT".into(),
        }
    }
}

#[derive(Clone)]
struct BridgeState {
    snapshot: Arc<RwLock<BridgeSnapshot>>,
    cmd_tx: mpsc::UnboundedSender<BridgeCommand>,
}

pub struct BridgeServer {
    snapshot: Arc<RwLock<BridgeSnapshot>>,
    shutdown: Arc<Notify>,
}

impl Drop for BridgeServer {
    fn drop(&mut self) {
        self.shutdown.notify_waiters();
    }
}

impl BridgeServer {
    /// Spawns the local HTTP bridge on `127.0.0.1:<port>` (default 26539) and optionally also
    /// binds Pear-compat port 26538 if `pear_compat` is true and port != 26538.
    pub fn spawn(
        port: u16,
        pear_compat: bool,
    ) -> (Self, mpsc::UnboundedReceiver<BridgeCommand>) {
        let snapshot = Arc::new(RwLock::new(BridgeSnapshot::default()));
        let shutdown = Arc::new(Notify::new());
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();

        let state = BridgeState {
            snapshot: snapshot.clone(),
            cmd_tx,
        };

        let mut ports = vec![port];
        if pear_compat && port != 26538 {
            ports.push(26538);
        }

        for p in ports {
            let st = state.clone();
            let sd = shutdown.clone();
            tokio::spawn(async move {
                let app = build_router(st);
                let addr = SocketAddr::from(([127, 0, 0, 1], p));
                match tokio::net::TcpListener::bind(addr).await {
                    Ok(listener) => {
                        info!("RustyYTMusic HTTP Bridge listening on http://{addr}");
                        let server = axum::serve(listener, app).with_graceful_shutdown(async move {
                            sd.notified().await;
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

        (Self { snapshot, shutdown }, cmd_rx)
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
        .with_state(state)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AuthResponse {
    access_token: String,
}

async fn handle_auth(Path(client_id): Path<String>) -> Json<AuthResponse> {
    Json(AuthResponse {
        access_token: format!("rusty-ytm-local-{client_id}"),
    })
}

async fn handle_song(State(st): State<BridgeState>) -> Json<serde_json::Value> {
    let snap = st.snapshot.read().unwrap_or_else(|e| e.into_inner());
    match &snap.song {
        Some(s) => Json(serde_json::to_value(s).unwrap_or_default()),
        None => Json(serde_json::json!({})),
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

async fn handle_post_shuffle(State(st): State<BridgeState>) -> Json<serde_json::Value> {
    let _ = st.cmd_tx.send(BridgeCommand::ToggleShuffle);
    Json(serde_json::json!({ "ok": true }))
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
) -> Json<serde_json::Value> {
    let count = body
        .and_then(|b| b.iteration)
        .unwrap_or(1)
        .clamp(1, 3);
    for _ in 0..count {
        let _ = st.cmd_tx.send(BridgeCommand::CycleRepeat);
    }
    Json(serde_json::json!({ "ok": true }))
}

async fn handle_toggle_play(State(st): State<BridgeState>) -> Json<serde_json::Value> {
    let _ = st.cmd_tx.send(BridgeCommand::PlayPause);
    Json(serde_json::json!({ "ok": true }))
}

async fn handle_next(State(st): State<BridgeState>) -> Json<serde_json::Value> {
    let _ = st.cmd_tx.send(BridgeCommand::Next);
    Json(serde_json::json!({ "ok": true }))
}

async fn handle_prev(State(st): State<BridgeState>) -> Json<serde_json::Value> {
    let _ = st.cmd_tx.send(BridgeCommand::Previous);
    Json(serde_json::json!({ "ok": true }))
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

    #[tokio::test]
    async fn bridge_endpoints_respond_correctly() {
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
            shuffle: true,
            repeat: RepeatMode::All,
            lyrics: None,
        }));
        let (tx, mut rx) = mpsc::unbounded_channel();
        let st = BridgeState {
            snapshot,
            cmd_tx: tx,
        };

        let song = handle_song(State(st.clone())).await;
        assert_eq!(song.0["videoId"], "dQw4w9WgXcQ");
        assert_eq!(song.0["isPaused"], false);

        let sh = handle_get_shuffle(State(st.clone())).await;
        assert!(sh.0.state);

        let rep = handle_get_repeat(State(st.clone())).await;
        assert_eq!(rep.0.mode, "ALL");

        let _ = handle_post_shuffle(State(st.clone())).await;
        assert!(matches!(rx.try_recv(), Ok(BridgeCommand::ToggleShuffle)));

        let _ = handle_switch_repeat(State(st), Some(Json(SwitchRepeatBody { iteration: Some(1) }))).await;
        assert!(matches!(rx.try_recv(), Ok(BridgeCommand::CycleRepeat)));
    }
}
