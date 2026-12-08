use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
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

const MAX_WS_CLIENTS: usize = 16;
const MAX_WS_PAYLOAD_BYTES: usize = 1024 * 1024;
const WS_WRITE_TIMEOUT: Duration = Duration::from_secs(10);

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
    pub active_ws_clients: Arc<AtomicUsize>,
}

struct WsClientGuard {
    counter: Arc<AtomicUsize>,
}

impl WsClientGuard {
    fn try_acquire(counter: &Arc<AtomicUsize>) -> Option<Self> {
        let mut current = counter.load(Ordering::Acquire);
        loop {
            if current >= MAX_WS_CLIENTS {
                return None;
            }
            match counter.compare_exchange_weak(
                current,
                current + 1,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => {
                    return Some(Self {
                        counter: Arc::clone(counter),
                    });
                }
                Err(actual) => current = actual,
            }
        }
    }
}

impl Drop for WsClientGuard {
    fn drop(&mut self) {
        self.counter.fetch_sub(1, Ordering::AcqRel);
    }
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

fn extract_single_utf8_header(headers: &HeaderMap, name: HeaderName) -> Result<Option<&str>, ()> {
    let mut values = headers.get_all(name).iter();
    let Some(first) = values.next() else {
        return Ok(None);
    };
    if values.next().is_some() {
        return Err(());
    }
    first.to_str().map(Some).map_err(|_| ())
}

fn validate_host_headers(headers: &HeaderMap) -> bool {
    match extract_single_utf8_header(headers, axum::http::header::HOST) {
        Ok(host) => is_host_allowed(host),
        Err(()) => false,
    }
}

fn validate_ws_headers(headers: &HeaderMap, allowed_origin: Option<&str>) -> bool {
    let Ok(origin) = extract_single_utf8_header(headers, axum::http::header::ORIGIN) else {
        return false;
    };
    let Ok(host) = extract_single_utf8_header(headers, axum::http::header::HOST) else {
        return false;
    };
    is_origin_allowed(origin, allowed_origin) && is_host_allowed(host)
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

async fn health_handler(headers: HeaderMap, State(state): State<BridgeServerState>) -> Response {
    if !validate_host_headers(&headers) {
        return (StatusCode::FORBIDDEN, "Host not allowed").into_response();
    }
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
    .into_response()
}

async fn ws_handler(
    headers: HeaderMap,
    State(state): State<BridgeServerState>,
    ws: WebSocketUpgrade,
) -> Response {
    if !validate_ws_headers(&headers, state.allowed_origin.as_deref()) {
        return (StatusCode::FORBIDDEN, "Origin or Host not allowed").into_response();
    }
    let Some(client_guard) = WsClientGuard::try_acquire(&state.active_ws_clients) else {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            "Too many active WebSocket clients",
        )
            .into_response();
    };
    ws.max_message_size(MAX_WS_PAYLOAD_BYTES)
        .max_frame_size(MAX_WS_PAYLOAD_BYTES)
        .on_upgrade(move |socket| handle_ws_connection(socket, state, client_guard))
}

async fn send_ws_text_bounded(
    ws_tx: &mut futures_util::stream::SplitSink<WebSocket, Message>,
    text: String,
) -> bool {
    matches!(
        tokio::time::timeout(WS_WRITE_TIMEOUT, ws_tx.send(Message::Text(text.into()))).await,
        Ok(Ok(()))
    )
}

async fn handle_ws_connection(
    socket: WebSocket,
    state: BridgeServerState,
    _client_guard: WsClientGuard,
) {
    let (mut ws_tx, mut ws_rx) = socket.split();
    let mut event_rx = state.event_tx.subscribe();
    let (local_tx, mut local_rx) = mpsc::channel::<BridgeEvent>(16);
    let initial_session = state.latest_session.read().await.clone();
    let initial_telemetry = state.latest_telemetry.read().await.clone();
    let latest_session = Arc::clone(&state.latest_session);
    let latest_telemetry = Arc::clone(&state.latest_telemetry);

    let mut send_task = tokio::spawn(async move {
        if let Ok(text) = serde_json::to_string(&initial_session)
            && !send_ws_text_bounded(&mut ws_tx, text).await
        {
            return;
        }
        if let Some(tel) = initial_telemetry
            && let Ok(text) = serde_json::to_string(&tel)
            && !send_ws_text_bounded(&mut ws_tx, text).await
        {
            return;
        }
        loop {
            tokio::select! {
                local_ev = local_rx.recv() => {
                    let Some(ev) = local_ev else { break; };
                    if let Ok(text) = serde_json::to_string(&ev)
                        && !send_ws_text_bounded(&mut ws_tx, text).await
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
                            if !send_ws_text_bounded(&mut ws_tx, text).await {
                                break;
                            }
                        }
                        Err(broadcast::error::RecvError::Lagged(skipped)) => {
                            tracing::warn!(skipped, "WebSocket client lagged behind bridge event broadcast");
                            let sess = latest_session.read().await.clone();
                            if let Ok(text) = serde_json::to_string(&sess)
                                && !send_ws_text_bounded(&mut ws_tx, text).await
                            {
                                break;
                            }
                            if let Some(tel) = latest_telemetry.read().await.clone()
                                && let Ok(text) = serde_json::to_string(&tel)
                                && !send_ws_text_bounded(&mut ws_tx, text).await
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

    loop {
        tokio::select! {
            _ = &mut send_task => {
                break;
            }
            next = ws_rx.next() => {
                match next {
                    Some(Ok(Message::Text(text))) => match serde_json::from_str::<BridgeCommand>(&text) {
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
                    Some(Ok(Message::Close(_))) => break,
                    Some(Ok(_)) => {}
                    Some(Err(err)) => {
                        tracing::warn!(error = %err, "WebSocket receive error; closing connection");
                        break;
                    }
                    None => break,
                }
            }
        }
    }

    send_task.abort();
}

#[cfg(test)]
mod tests {
    use axum::http::{HeaderMap, HeaderValue};

    use super::{is_host_allowed, is_origin_allowed, validate_host_headers, validate_ws_headers};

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

    #[test]
    fn rejects_non_utf8_and_duplicate_origin_and_host_headers() -> anyhow::Result<()> {
        let non_utf8 = HeaderValue::from_bytes(&[0xff, 0xfe])?;

        let mut bad_origin_headers = HeaderMap::new();
        bad_origin_headers.insert(axum::http::header::ORIGIN, non_utf8.clone());
        assert!(!validate_ws_headers(&bad_origin_headers, None));

        let mut bad_host_headers = HeaderMap::new();
        bad_host_headers.insert(axum::http::header::HOST, non_utf8);
        assert!(!validate_ws_headers(&bad_host_headers, None));
        assert!(!validate_host_headers(&bad_host_headers));

        let mut dup_origin_headers = HeaderMap::new();
        dup_origin_headers.append(
            axum::http::header::ORIGIN,
            HeaderValue::from_static("http://localhost:8787"),
        );
        dup_origin_headers.append(
            axum::http::header::ORIGIN,
            HeaderValue::from_static("http://localhost:8787"),
        );
        assert!(!validate_ws_headers(&dup_origin_headers, None));

        let mut dup_host_headers = HeaderMap::new();
        dup_host_headers.append(
            axum::http::header::HOST,
            HeaderValue::from_static("127.0.0.1:8765"),
        );
        dup_host_headers.append(
            axum::http::header::HOST,
            HeaderValue::from_static("127.0.0.1:8765"),
        );
        assert!(!validate_ws_headers(&dup_host_headers, None));
        assert!(!validate_host_headers(&dup_host_headers));
        Ok(())
    }
}
