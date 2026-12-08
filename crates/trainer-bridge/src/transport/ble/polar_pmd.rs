use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use tokio::sync::{RwLock, mpsc, watch};
use zbus::Connection;
use zbus::fdo::PropertiesProxy;
use zbus::zvariant::{OwnedObjectPath, Value};

use crate::protocol::{
    HrvMeasurementPhase, PolarAccelerometerSample as ProtocolAccelerometerSample,
};
use crate::transport::ble::bluez::{
    BLUEZ_SERVICE, GATT_CHAR_IFACE, GATT_NOTIFY_TIMEOUT, extract_byte_array, gatt_write_value,
};
use crate::transport::ble::state::{
    BleSharedState, LIVE_ACC_HISTORY_SAMPLES, LIVE_ECG_HISTORY_SAMPLES, NotifyKind,
    NotifySubscription,
};
use crate::transport::ble_parse::{parse_polar_acc_frame, parse_polar_ecg_frame};
use crate::transport::extend_capped;

pub(super) const PMD_CONTROL_POINT_UUID: &str = "fb005c81-02e7-f387-1cad-8acd2d8df0c8";
pub(super) const PMD_DATA_UUID: &str = "fb005c82-02e7-f387-1cad-8acd2d8df0c8";
pub(super) const BATTERY_LEVEL_UUID: &str = "00002a19-0000-1000-8000-00805f9b34fb";

const ECG_SAMPLE_RATE_HZ: u32 = 130;

pub(super) const PMD_STOP_ECG: [u8; 2] = [0x03, 0x00];
pub(super) const PMD_START_ECG: [u8; 10] = [
    0x02,
    0x00,
    0x00,
    0x01,
    (ECG_SAMPLE_RATE_HZ & 0xff) as u8,
    ((ECG_SAMPLE_RATE_HZ >> 8) & 0xff) as u8,
    0x01,
    0x01,
    0x0e,
    0x00,
];
pub(super) const PMD_STOP_ACC: [u8; 2] = [0x03, 0x02];
pub(super) const PMD_START_ACC: [u8; 14] = [
    0x02, 0x02, 0x00, 0x01, 0x64, 0x00, 0x01, 0x01, 0x10, 0x00, 0x02, 0x01, 0x08, 0x00,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PmdCommand {
    StartHrvEcg,
    StartLiveEcg,
    StopEcgIfUnused,
    StartLiveAcc,
    StopLiveAcc,
}

pub(super) async fn pmd_writer_loop(
    state: Arc<RwLock<BleSharedState>>,
    mut pmd_rx: mpsc::Receiver<PmdCommand>,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    loop {
        let cmd = tokio::select! {
            changed = shutdown_rx.changed() => {
                if changed.is_err() || *shutdown_rx.borrow() {
                    break;
                }
                continue;
            }
            maybe_cmd = pmd_rx.recv() => {
                let Some(cmd) = maybe_cmd else { break; };
                cmd
            }
        };

        match cmd {
            PmdCommand::StartHrvEcg => {
                let (control, already_running, data_missing) = {
                    let guard = state.read().await;
                    (
                        guard.pmd_control_point.clone(),
                        guard.live_stream.ecg_running,
                        guard.pmd_data_path.is_none(),
                    )
                };
                if data_missing {
                    tracing::warn!("Polar PMD ECG data characteristic unavailable");
                }
                let Some((conn, control_path)) = control else {
                    continue;
                };
                if !already_running {
                    let _ = gatt_write_value(&conn, &control_path, &PMD_STOP_ECG).await;
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    if gatt_write_value(&conn, &control_path, &PMD_START_ECG)
                        .await
                        .is_ok()
                    {
                        let mut guard = state.write().await;
                        guard.hrv_measurement.ecg_available = true;
                        guard.hrv_measurement.ecg_running = true;
                        guard.live_stream.ecg_running = true;
                    }
                } else {
                    let mut guard = state.write().await;
                    guard.hrv_measurement.ecg_available = true;
                    guard.hrv_measurement.ecg_running = true;
                }
            }
            PmdCommand::StartLiveEcg => {
                let (control, already_running) = {
                    let guard = state.read().await;
                    (
                        guard.pmd_control_point.clone(),
                        guard.live_stream.ecg_running || guard.hrv_measurement.ecg_running,
                    )
                };
                let Some((conn, control_path)) = control else {
                    continue;
                };
                let ecg_started = if !already_running {
                    let _ = gatt_write_value(&conn, &control_path, &PMD_STOP_ECG).await;
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    gatt_write_value(&conn, &control_path, &PMD_START_ECG)
                        .await
                        .is_ok()
                } else {
                    true
                };
                let mut guard = state.write().await;
                guard.live_stream.ecg_running = ecg_started;
            }
            PmdCommand::StopEcgIfUnused => {
                let pmd_control = {
                    let mut guard = state.write().await;
                    let keep_ecg =
                        guard.live_stream.ecg_requested || guard.hrv_measurement.ecg_running;
                    if keep_ecg {
                        None
                    } else {
                        guard.live_stream.ecg_running = false;
                        guard.pmd_control_point.clone()
                    }
                };
                if let Some((conn, control_path)) = pmd_control {
                    let _ = gatt_write_value(&conn, &control_path, &PMD_STOP_ECG).await;
                }
            }
            PmdCommand::StartLiveAcc => {
                let (control, already_running) = {
                    let guard = state.read().await;
                    (
                        guard.pmd_control_point.clone(),
                        guard.live_stream.acc_running,
                    )
                };
                let Some((conn, control_path)) = control else {
                    continue;
                };
                let acc_started = if !already_running {
                    let _ = gatt_write_value(&conn, &control_path, &PMD_STOP_ACC).await;
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    gatt_write_value(&conn, &control_path, &PMD_START_ACC)
                        .await
                        .is_ok()
                } else {
                    true
                };
                let mut guard = state.write().await;
                guard.live_stream.acc_running = acc_started;
            }
            PmdCommand::StopLiveAcc => {
                let pmd_control = {
                    let mut guard = state.write().await;
                    if guard.live_stream.acc_requested {
                        None
                    } else {
                        guard.live_stream.acc_running = false;
                        guard.pmd_control_point.clone()
                    }
                };
                if let Some((conn, control_path)) = pmd_control {
                    let _ = gatt_write_value(&conn, &control_path, &PMD_STOP_ACC).await;
                }
            }
        }
    }
}

pub(super) async fn spawn_pmd_control_listener(
    conn: Connection,
    char_path: OwnedObjectPath,
    state: Arc<RwLock<BleSharedState>>,
) {
    let key = char_path.as_str().to_string();
    {
        let guard = state.read().await;
        if guard.subscribed_chars.contains_key(&key) {
            return;
        }
    }

    let Ok(props_builder) = PropertiesProxy::builder(&conn).destination(BLUEZ_SERVICE) else {
        return;
    };
    let Ok(props_builder) = props_builder.path(char_path.clone()) else {
        return;
    };
    let Ok(props) = props_builder.build().await else {
        return;
    };
    let Ok(mut stream) = props.receive_properties_changed().await else {
        return;
    };
    let Ok(char_proxy) =
        zbus::Proxy::new(&conn, BLUEZ_SERVICE, char_path.clone(), GATT_CHAR_IFACE).await
    else {
        return;
    };
    if !matches!(
        tokio::time::timeout(
            GATT_NOTIFY_TIMEOUT,
            char_proxy.call::<_, _, ()>("StartNotify", &()),
        )
        .await,
        Ok(Ok(()))
    ) {
        return;
    }

    let mut guard = state.write().await;
    if guard.subscribed_chars.contains_key(&key) {
        return;
    }
    guard.next_subscription_id = guard.next_subscription_id.wrapping_add(1);
    let subscription_id = guard.next_subscription_id;
    let listener_state = Arc::clone(&state);
    let listener_key = key.clone();
    let handle = tokio::spawn(async move {
        while let Some(_signal) = stream.next().await {}
        let mut guard = listener_state.write().await;
        if guard
            .subscribed_chars
            .get(&listener_key)
            .is_some_and(|sub| sub.id == subscription_id)
        {
            guard.subscribed_chars.remove(&listener_key);
        }
    });
    guard.subscribed_chars.insert(
        key,
        NotifySubscription {
            id: subscription_id,
            kind: NotifyKind::PmdControl,
            abort_handle: handle.abort_handle(),
        },
    );
}

pub(super) async fn spawn_pmd_data_listener(
    conn: Connection,
    char_path: OwnedObjectPath,
    state: Arc<RwLock<BleSharedState>>,
) {
    let key = char_path.as_str().to_string();
    {
        let guard = state.read().await;
        if guard.subscribed_chars.contains_key(&key) {
            return;
        }
    }

    let Ok(props_builder) = PropertiesProxy::builder(&conn).destination(BLUEZ_SERVICE) else {
        return;
    };
    let Ok(props_builder) = props_builder.path(char_path.clone()) else {
        return;
    };
    let Ok(props) = props_builder.build().await else {
        return;
    };
    let Ok(mut stream) = props.receive_properties_changed().await else {
        return;
    };
    let Ok(char_proxy) =
        zbus::Proxy::new(&conn, BLUEZ_SERVICE, char_path.clone(), GATT_CHAR_IFACE).await
    else {
        return;
    };
    if !matches!(
        tokio::time::timeout(
            GATT_NOTIFY_TIMEOUT,
            char_proxy.call::<_, _, ()>("StartNotify", &()),
        )
        .await,
        Ok(Ok(()))
    ) {
        return;
    }

    let mut guard = state.write().await;
    if guard.subscribed_chars.contains_key(&key) {
        return;
    }
    guard.next_subscription_id = guard.next_subscription_id.wrapping_add(1);
    let subscription_id = guard.next_subscription_id;
    let listener_state = Arc::clone(&state);
    let listener_key = key.clone();
    let handle = tokio::spawn(async move {
        while let Some(signal) = stream.next().await {
            let Ok(args) = signal.args() else {
                continue;
            };
            let Some(val) = args.changed_properties().get("Value") else {
                continue;
            };
            let bytes = extract_byte_array(val);
            let mut guard = listener_state.write().await;
            if let Some(samples) = parse_polar_ecg_frame(&bytes) {
                guard.live_stream.ecg_running =
                    guard.live_stream.ecg_requested || guard.hrv_measurement.ecg_running;
                if guard.live_stream.ecg_requested
                    || guard.hrv_measurement.phase == HrvMeasurementPhase::Measuring
                {
                    extend_capped(
                        &mut guard.live_stream.recent_ecg_uv,
                        samples.iter().copied(),
                        LIVE_ECG_HISTORY_SAMPLES,
                    );
                }
                if guard.hrv_measurement.phase == HrvMeasurementPhase::Measuring {
                    guard.hrv_measurement.ecg_available = true;
                    extend_capped(
                        &mut guard.hrv_measurement.ecg_samples_uv,
                        samples,
                        LIVE_ECG_HISTORY_SAMPLES,
                    );
                }
                continue;
            }
            if let Some(samples) = parse_polar_acc_frame(&bytes) {
                guard.live_stream.acc_running = guard.live_stream.acc_requested;
                if guard.live_stream.acc_requested {
                    extend_capped(
                        &mut guard.live_stream.recent_acc,
                        samples
                            .into_iter()
                            .map(|sample| ProtocolAccelerometerSample {
                                x_mg: sample.x_mg,
                                y_mg: sample.y_mg,
                                z_mg: sample.z_mg,
                            }),
                        LIVE_ACC_HISTORY_SAMPLES,
                    );
                }
            }
        }
        let mut guard = listener_state.write().await;
        if guard
            .subscribed_chars
            .get(&listener_key)
            .is_some_and(|sub| sub.id == subscription_id)
        {
            guard.subscribed_chars.remove(&listener_key);
        }
    });
    guard.subscribed_chars.insert(
        key,
        NotifySubscription {
            id: subscription_id,
            kind: NotifyKind::PmdData,
            abort_handle: handle.abort_handle(),
        },
    );
}

pub(super) async fn spawn_battery_listener(
    conn: Connection,
    char_path: OwnedObjectPath,
    state: Arc<RwLock<BleSharedState>>,
) {
    let key = char_path.as_str().to_string();
    {
        let guard = state.read().await;
        if guard.subscribed_chars.contains_key(&key) {
            return;
        }
    }

    let Ok(props_builder) = PropertiesProxy::builder(&conn).destination(BLUEZ_SERVICE) else {
        return;
    };
    let Ok(props_builder) = props_builder.path(char_path.clone()) else {
        return;
    };
    let Ok(props) = props_builder.build().await else {
        return;
    };
    let Ok(mut stream) = props.receive_properties_changed().await else {
        return;
    };
    let Ok(char_proxy) =
        zbus::Proxy::new(&conn, BLUEZ_SERVICE, char_path.clone(), GATT_CHAR_IFACE).await
    else {
        return;
    };
    let _ = tokio::time::timeout(
        GATT_NOTIFY_TIMEOUT,
        char_proxy.call::<_, _, ()>("StartNotify", &()),
    )
    .await;

    if let Ok(char_iface) = zbus::names::InterfaceName::try_from(GATT_CHAR_IFACE)
        && let Ok(initial_val) = props.get(char_iface, "Value").await
    {
        let bytes = extract_byte_array(&Value::from(initial_val));
        if let Some(&battery_pct) = bytes.first() {
            let mut guard = state.write().await;
            guard.live_stream.battery_pct = Some(battery_pct.min(100));
        }
    }

    let mut guard = state.write().await;
    if guard.subscribed_chars.contains_key(&key) {
        return;
    }
    guard.next_subscription_id = guard.next_subscription_id.wrapping_add(1);
    let subscription_id = guard.next_subscription_id;
    let listener_state = Arc::clone(&state);
    let listener_key = key.clone();
    let handle = tokio::spawn(async move {
        while let Some(signal) = stream.next().await {
            let Ok(args) = signal.args() else {
                continue;
            };
            let Some(val) = args.changed_properties().get("Value") else {
                continue;
            };
            let bytes = extract_byte_array(val);
            if let Some(&battery_pct) = bytes.first() {
                let mut guard = listener_state.write().await;
                guard.live_stream.battery_pct = Some(battery_pct.min(100));
            }
        }
        let mut guard = listener_state.write().await;
        if guard
            .subscribed_chars
            .get(&listener_key)
            .is_some_and(|sub| sub.id == subscription_id)
        {
            guard.subscribed_chars.remove(&listener_key);
        }
    });
    guard.subscribed_chars.insert(
        key,
        NotifySubscription {
            id: subscription_id,
            kind: NotifyKind::Battery,
            abort_handle: handle.abort_handle(),
        },
    );
}
