use std::sync::Arc;

use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use tokio::sync::{broadcast, mpsc};
use tower_http::cors::{AllowOrigin, CorsLayer};

use crate::protocol::{BridgeCommand, BridgeEvent, SensorStatus, WorkoutExecutionState};
use crate::storage::sqlite::SqliteStore;
use crate::transport::TrainerTransport;

#[derive(Clone)]
pub struct BridgeServerState {
    pub command_tx: mpsc::Sender<BridgeCommand>,
    pub event_tx: broadcast::Sender<BridgeEvent>,
    pub transport: Arc<dyn TrainerTransport>,
    pub store: SqliteStore,
    pub allowed_origin: Option<String>,
    pub current_state: Arc<tokio::sync::RwLock<WorkoutExecutionState>>,
    pub latest_session: Arc<tokio::sync::RwLock<BridgeEvent>>,
    pub latest_telemetry: Arc<tokio::sync::RwLock<Option<BridgeEvent>>>,
}

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    version: &'static str,
    transport: String,
    trainer: crate::protocol::SensorConnectionState,
    hr: crate::protocol::SensorConnectionState,
    workout_state: WorkoutExecutionState,
    pending_uploads: usize,
    last_upload_error: Option<String>,
    unfinished_rides: Vec<RecoveredRideSummary>,
}

#[derive(Serialize)]
struct RecoveredRideSummary {
    ride_uuid: String,
    name: String,
    started_at: String,
    sample_count: i64,
}

fn canonical_http_origin(raw: &str) -> Option<String> {
    let url = reqwest::Url::parse(raw.trim()).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    if !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    url.host_str()?;
    Some(url.origin().ascii_serialization())
}

fn is_loopback_host(host: &str) -> bool {
    let bare = host.trim_matches(['[', ']']).to_ascii_lowercase();
    matches!(bare.as_str(), "localhost" | "127.0.0.1" | "::1")
}

fn is_origin_allowed(origin: Option<&str>, extra_allowed: Option<&str>) -> bool {
    let Some(raw) = origin else {
        // Non-browser local clients (CLI / automated drivers) may omit Origin
        return true;
    };
    let Ok(url) = reqwest::Url::parse(raw.trim()) else {
        return false;
    };
    if !matches!(url.scheme(), "http" | "https") {
        return false;
    }
    if !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    if let Some(host) = url.host_str()
        && is_loopback_host(host)
    {
        return true;
    }
    let Some(req_origin) = canonical_http_origin(raw) else {
        return false;
    };
    if let Some(allowed) = extra_allowed
        && !allowed.trim().is_empty()
    {
        return allowed
            .split(',')
            .filter_map(canonical_http_origin)
            .any(|item| item == req_origin);
    }
    false
}

fn is_host_allowed(host: Option<&str>) -> bool {
    let Some(raw) = host else {
        return true;
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return false;
    }
    let Ok(url) = reqwest::Url::parse(&format!("http://{trimmed}")) else {
        return false;
    };
    if url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return false;
    }
    url.host_str().is_some_and(is_loopback_host)
}

pub fn build_router(state: BridgeServerState) -> Router {
    let allowed_origin = state.allowed_origin.clone();
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(move |origin: &HeaderValue, _req| {
            origin
                .to_str()
                .ok()
                .is_some_and(|raw| is_origin_allowed(Some(raw), allowed_origin.as_deref()))
        }))
        .allow_methods([Method::GET, Method::OPTIONS]);
    Router::new()
        .route("/health", get(health_handler))
        .route("/ws", get(ws_handler))
        .layer(cors)
        .with_state(state)
}

async fn health_handler(State(state): State<BridgeServerState>) -> Json<HealthResponse> {
    let (_, sensors): (_, SensorStatus) = state.transport.read_sample().await;
    let workout_state = *state.current_state.read().await;
    let pending_uploads = state.store.pending_upload_count().unwrap_or(0);
    let last_upload_error = state.store.latest_upload_error().ok().flatten();
    let unfinished_rides = state
        .store
        .detect_unfinished_rides()
        .unwrap_or_default()
        .into_iter()
        .map(|ride| RecoveredRideSummary {
            ride_uuid: ride.ride_uuid,
            name: ride.name,
            started_at: ride.started_at,
            sample_count: ride.sample_count,
        })
        .collect();

    Json(HealthResponse {
        status: "ok",
        version: env!("CARGO_PKG_VERSION"),
        transport: sensors.transport,
        trainer: sensors.trainer,
        hr: sensors.hr,
        workout_state,
        pending_uploads,
        last_upload_error,
        unfinished_rides,
    })
}

async fn ws_handler(
    headers: HeaderMap,
    State(state): State<BridgeServerState>,
    ws: WebSocketUpgrade,
) -> Response {
    let origin = headers
        .get(axum::http::header::ORIGIN)
        .and_then(|v| v.to_str().ok());
    let host = headers
        .get(axum::http::header::HOST)
        .and_then(|v| v.to_str().ok());
    if !is_origin_allowed(origin, state.allowed_origin.as_deref()) || !is_host_allowed(host) {
        return (StatusCode::FORBIDDEN, "Origin or Host not allowed").into_response();
    }
    ws.max_message_size(256 * 1024)
        .max_frame_size(256 * 1024)
        .on_upgrade(move |socket| handle_ws_connection(socket, state))
}

async fn handle_ws_connection(socket: WebSocket, state: BridgeServerState) {
    let (mut ws_tx, mut ws_rx) = socket.split();
    let mut event_rx = state.event_tx.subscribe();
    let (local_tx, mut local_rx) = mpsc::channel::<BridgeEvent>(16);
    let initial_session = state.latest_session.read().await.clone();
    let initial_telemetry = state.latest_telemetry.read().await.clone();
    let latest_session = Arc::clone(&state.latest_session);
    let latest_telemetry = Arc::clone(&state.latest_telemetry);

    let send_task = tokio::spawn(async move {
        if let Ok(text) = serde_json::to_string(&initial_session)
            && ws_tx.send(Message::Text(text.into())).await.is_err()
        {
            return;
        }
        if let Some(tel) = initial_telemetry
            && let Ok(text) = serde_json::to_string(&tel)
            && ws_tx.send(Message::Text(text.into())).await.is_err()
        {
            return;
        }
        loop {
            tokio::select! {
                local_ev = local_rx.recv() => {
                    let Some(ev) = local_ev else { break; };
                    if let Ok(text) = serde_json::to_string(&ev)
                        && ws_tx.send(Message::Text(text.into())).await.is_err()
                    {
                        break;
                    }
                }
                res = event_rx.recv() => {
                    match res {
                        Ok(ev) => {
                            let Ok(text) = serde_json::to_string(&ev) else {
                                continue;
                            };
                            if ws_tx.send(Message::Text(text.into())).await.is_err() {
                                break;
                            }
                        }
                        Err(broadcast::error::RecvError::Lagged(skipped)) => {
                            tracing::warn!(skipped, "WebSocket client lagged behind bridge event broadcast");
                            let sess = latest_session.read().await.clone();
                            if let Ok(text) = serde_json::to_string(&sess)
                                && ws_tx.send(Message::Text(text.into())).await.is_err()
                            {
                                break;
                            }
                            if let Some(tel) = latest_telemetry.read().await.clone()
                                && let Ok(text) = serde_json::to_string(&tel)
                                && ws_tx.send(Message::Text(text.into())).await.is_err()
                            {
                                break;
                            }
                        }
                        Err(broadcast::error::RecvError::Closed) => break,
                    }
                }
            }
        }
    });

    while let Some(Ok(msg)) = ws_rx.next().await {
        match msg {
            Message::Text(text) => match serde_json::from_str::<BridgeCommand>(&text) {
                Ok(cmd) => {
                    if let Err(err) = cmd.validate() {
                        let _ = local_tx.try_send(BridgeEvent::Error {
                            code: "INVALID_COMMAND".to_string(),
                            message: err,
                        });
                        continue;
                    }
                    if state.command_tx.send(cmd).await.is_err() {
                        break;
                    }
                }
                Err(err) => {
                    let _ = local_tx.try_send(BridgeEvent::Error {
                        code: "INVALID_COMMAND".to_string(),
                        message: err.to_string(),
                    });
                }
            },
            Message::Close(_) => break,
            _ => {}
        }
    }

    send_task.abort();
}

#[cfg(test)]
mod tests {
    use super::{is_host_allowed, is_origin_allowed};

    #[test]
    fn origin_and_host_validation_blocks_spoofing_and_dns_rebinding() {
        assert!(is_origin_allowed(None, None));
        assert!(is_origin_allowed(Some("http://localhost:8787"), None));
        assert!(is_origin_allowed(Some("http://127.0.0.1:8787"), None));
        assert!(is_origin_allowed(Some("http://[::1]:8787"), None));
        assert!(is_origin_allowed(
            Some("https://paincave.example.workers.dev"),
            Some("https://paincave.example.workers.dev")
        ));

        // Prefix spoofing / credentials / non-allowed origins must be rejected
        assert!(!is_origin_allowed(Some("http://localhost.evil.com"), None));
        assert!(!is_origin_allowed(Some("http://127.0.0.1.evil.com"), None));
        assert!(!is_origin_allowed(
            Some("http://user:pass@localhost:8787"),
            None
        ));
        assert!(!is_origin_allowed(Some("https://evil.example"), None));
        assert!(!is_origin_allowed(
            Some("https://paincave.example.workers.dev.evil.com"),
            Some("https://paincave.example.workers.dev")
        ));

        assert!(is_host_allowed(None));
        assert!(is_host_allowed(Some("127.0.0.1:8765")));
        assert!(is_host_allowed(Some("localhost:18765")));
        assert!(is_host_allowed(Some("[::1]:8765")));
        assert!(!is_host_allowed(Some("")));
        assert!(!is_host_allowed(Some("evil.example:8765")));
        assert!(!is_host_allowed(Some("127.0.0.1.evil.com:8765")));
    }
}
