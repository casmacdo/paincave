pub mod engine;
pub mod fit;
pub mod physiology;
pub mod protocol;
pub mod route;
pub mod server;
pub mod storage;
pub mod transport;
pub mod uploader;

use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::time::Duration;

use tokio::sync::{Notify, RwLock, broadcast, mpsc};
use tokio::task::JoinHandle;

use crate::engine::workout::WorkoutEngine;
use crate::protocol::{BridgeCommand, BridgeEvent, WorkoutExecutionState};
use crate::server::{BridgeServerState, build_router};
use crate::storage::sqlite::SqliteStore;
use crate::transport::TrainerTransport;
use crate::uploader::{UploaderConfig, run_uploader_loop_with_shutdown};

pub struct RunningBridgeHandle {
    pub local_addr: std::net::SocketAddr,
    pub shutdown_tx: tokio::sync::oneshot::Sender<()>,
    engine_handle: JoinHandle<()>,
    uploader_handle: JoinHandle<()>,
    server_handle: JoinHandle<()>,
}

impl RunningBridgeHandle {
    pub async fn shutdown_and_wait(self, timeout: Duration) {
        let _ = self.shutdown_tx.send(());
        let engine_handle = self.engine_handle;
        let uploader_handle = self.uploader_handle;
        let server_handle = self.server_handle;
        let wait_all = async {
            let _ = tokio::join!(engine_handle, uploader_handle, server_handle);
        };
        if tokio::time::timeout(timeout, wait_all).await.is_err() {
            tracing::warn!(
                timeout_ms = timeout.as_millis(),
                "Timed out waiting for bridge background tasks to shut down"
            );
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct BridgeServiceOptions {
    pub synthetic_route: bool,
}

pub async fn start_bridge_service(
    transport: Arc<dyn TrainerTransport>,
    store: SqliteStore,
    uploader_config: UploaderConfig,
    port: u16,
    time_scale: u32,
    allowed_origin: Option<String>,
) -> anyhow::Result<RunningBridgeHandle> {
    start_bridge_service_with_options(
        transport,
        store,
        uploader_config,
        port,
        time_scale,
        allowed_origin,
        BridgeServiceOptions::default(),
    )
    .await
}

pub async fn start_bridge_service_with_options(
    transport: Arc<dyn TrainerTransport>,
    store: SqliteStore,
    uploader_config: UploaderConfig,
    port: u16,
    time_scale: u32,
    allowed_origin: Option<String>,
    options: BridgeServiceOptions,
) -> anyhow::Result<RunningBridgeHandle> {
    let unfinished = store.detect_unfinished_rides()?;
    let newest_unfinished = unfinished
        .iter()
        .max_by(|left, right| left.started_at.cmp(&right.started_at))
        .cloned();
    if let Ok(pruned) =
        store.prune_empty_orphaned_rides(newest_unfinished.as_ref().map(|r| r.ride_uuid.as_str()))
        && pruned > 0
    {
        tracing::info!(
            pruned,
            "Pruned empty orphaned unfinished rides from crash-recovery DB"
        );
    }
    for ride in &unfinished {
        tracing::warn!(
            ride_uuid = %ride.ride_uuid,
            name = %ride.name,
            samples = ride.sample_count,
            "Detected unfinished ride in local crash-recovery DB"
        );
    }

    let (cmd_tx, mut cmd_rx) = mpsc::channel::<BridgeCommand>(64);
    let (event_tx, _) = broadcast::channel::<BridgeEvent>(128);
    let upload_notify = Arc::new(Notify::new());

    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
    let (shutdown_watch_tx, shutdown_watch_rx) = tokio::sync::watch::channel(false);

    let uploader_store = store.clone();
    let uploader_notify = Arc::clone(&upload_notify);
    let uploader_event_tx = event_tx.clone();
    let uploader_shutdown = shutdown_watch_rx.clone();
    let uploader_handle = tokio::spawn(async move {
        run_uploader_loop_with_shutdown(
            uploader_store,
            uploader_config,
            uploader_notify,
            uploader_event_tx,
            uploader_shutdown,
        )
        .await;
    });

    let mut engine = WorkoutEngine::new(Arc::clone(&transport), store.clone(), upload_notify)
        .with_synthetic_route(options.synthetic_route);
    if let Some(recovered) = newest_unfinished {
        match (
            store.load_ride_metadata(&recovered.ride_uuid),
            store.load_ride_samples(&recovered.ride_uuid),
        ) {
            (Ok(meta_json), Ok(samples)) => {
                tracing::info!(
                    ride_uuid = %recovered.ride_uuid,
                    name = %recovered.name,
                    samples = samples.len(),
                    "Restoring unfinished ride in a paused recovery state"
                );
                engine.recover_active_ride(
                    &recovered.ride_uuid,
                    &recovered.name,
                    &recovered.started_at,
                    meta_json.as_deref(),
                    samples,
                );
            }
            (Err(err), _) | (_, Err(err)) => {
                tracing::error!(
                    error = %err,
                    ride_uuid = %recovered.ride_uuid,
                    "Failed to load unfinished ride recovery state"
                );
            }
        }
    }
    let current_state = Arc::new(RwLock::new(engine.state()));
    let latest_session = Arc::new(RwLock::new(engine.session_state_event()));
    let latest_telemetry = Arc::new(RwLock::new(None));
    let engine_event_tx = event_tx.clone();
    let engine_state = Arc::clone(&current_state);
    let engine_latest_session = Arc::clone(&latest_session);
    let engine_latest_telemetry = Arc::clone(&latest_telemetry);
    let mut engine_shutdown = shutdown_watch_rx;
    let tick_ms = (1000 / u64::from(time_scale.max(1))).max(5);

    let engine_handle = tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_millis(tick_ms));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut route_position_ticker = tokio::time::interval(Duration::from_millis(250));
        route_position_ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                changed = engine_shutdown.changed() => {
                    if changed.is_err() || *engine_shutdown.borrow() {
                        engine.release_trainer_load().await;
                        break;
                    }
                }
                _ = route_position_ticker.tick() => {
                    if let Some(ev) = engine.interpolated_route_position_frame() {
                        let _ = engine_event_tx.send(ev);
                    }
                }
                Some(cmd) = cmd_rx.recv() => {
                    let events = engine.handle_command(cmd).await;
                    *engine_state.write().await = engine.state();
                    *engine_latest_session.write().await = engine.session_state_event();
                    for ev in events {
                        if matches!(&ev, BridgeEvent::Telemetry { .. }) {
                            *engine_latest_telemetry.write().await = Some(ev.clone());
                        }
                        let _ = engine_event_tx.send(ev);
                    }
                }
                _ = ticker.tick() => {
                    let prev_state = engine.state();
                    let ev = engine.tick_one_second().await;
                    let cur_state = engine.state();
                    *engine_state.write().await = cur_state;
                    *engine_latest_telemetry.write().await = Some(ev.clone());
                    if cur_state != WorkoutExecutionState::Idle {
                        *engine_latest_session.write().await = engine.session_state_event();
                    }
                    let _ = engine_event_tx.send(ev);
                    if prev_state != WorkoutExecutionState::Completed
                        && cur_state == WorkoutExecutionState::Completed
                        && let Some(summary) =
                            engine.build_current_ride_summary(None, None, None, None, None)
                    {
                        let _ = engine_event_tx.send(BridgeEvent::RideSummaryPreview {
                            summary: Box::new(summary),
                            sample_count: engine.sample_count(),
                        });
                    }
                }
            }
        }
    });

    let server_state = BridgeServerState {
        command_tx: cmd_tx,
        event_tx,
        transport,
        store,
        allowed_origin,
        current_state,
        latest_session,
        latest_telemetry,
        active_ws_clients: Arc::new(AtomicUsize::new(0)),
    };

    let router = build_router(server_state);
    let bind_addr = format!("127.0.0.1:{port}");
    let listener = tokio::net::TcpListener::bind(&bind_addr).await?;
    let local_addr = listener.local_addr()?;

    let server_handle = tokio::spawn(async move {
        let server = axum::serve(listener, router).with_graceful_shutdown(async move {
            let _ = shutdown_rx.await;
            let _ = shutdown_watch_tx.send(true);
        });
        if let Err(err) = server.await {
            tracing::error!(error = %err, "Axum bridge server exited with error");
        }
    });

    Ok(RunningBridgeHandle {
        local_addr,
        shutdown_tx,
        engine_handle,
        uploader_handle,
        server_handle,
    })
}
