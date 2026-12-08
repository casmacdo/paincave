use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use tokio::sync::{Notify, RwLock, watch};
use zbus::Connection;
use zbus::fdo::{ObjectManagerProxy, PropertiesProxy};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use crate::transport::ble::polar_pmd::{
    BATTERY_LEVEL_UUID, PMD_CONTROL_POINT_UUID, PMD_DATA_UUID, spawn_battery_listener,
    spawn_pmd_control_listener, spawn_pmd_data_listener,
};
use crate::transport::ble::state::{
    BleSharedState, DeviceReconnectBackoff, DiscoveredBleDevice, HrConnectionPhase, NotifyKind,
    NotifySubscription, apply_notify_bytes_to_state, clear_all_ble_state,
    clear_device_subscriptions, clear_hr_state, clear_trainer_state,
};
use crate::transport::ble_parse::{
    CYCLING_POWER_MEASUREMENT_UUID, CYCLING_POWER_SERVICE_UUID, FTMS_CONTROL_POINT_UUID,
    FTMS_INDOOR_BIKE_DATA_UUID, FTMS_SERVICE_UUID, HR_MEASUREMENT_UUID, HR_SERVICE_UUID,
    encode_request_control,
};

pub(super) const BLUEZ_SERVICE: &str = "org.bluez";
pub(super) const ADAPTER_IFACE: &str = "org.bluez.Adapter1";
pub(super) const DEVICE_IFACE: &str = "org.bluez.Device1";
pub(super) const GATT_CHAR_IFACE: &str = "org.bluez.GattCharacteristic1";
const BATTERY_IFACE: &str = "org.bluez.Battery1";
const DISCOVERY_INTERVAL: Duration = Duration::from_secs(30);
const DEVICE_CONNECT_TIMEOUT: Duration = Duration::from_secs(12);
const DEVICE_SERVICES_TIMEOUT: Duration = Duration::from_secs(12);
pub(super) const GATT_NOTIFY_TIMEOUT: Duration = Duration::from_secs(5);
const GATT_DISCOVERY_TIMEOUT: Duration = Duration::from_secs(5);

async fn sleep_or_shutdown(duration: Duration, shutdown_rx: &mut watch::Receiver<bool>) -> bool {
    if *shutdown_rx.borrow() {
        return true;
    }
    tokio::select! {
        changed = shutdown_rx.changed() => changed.is_err() || *shutdown_rx.borrow(),
        _ = tokio::time::sleep(duration) => false,
    }
}

pub async fn probe_ble_devices(seconds: u64) -> anyhow::Result<Vec<DiscoveredBleDevice>> {
    let conn = Connection::system().await?;
    let obj_mgr = ObjectManagerProxy::builder(&conn)
        .destination(BLUEZ_SERVICE)?
        .path("/")?
        .build()
        .await?;

    let initial_objects = obj_mgr.get_managed_objects().await?;
    let adapter_path = find_first_adapter(&initial_objects).ok_or_else(|| {
        anyhow::anyhow!("No BlueZ Bluetooth adapter found on D-Bus (org.bluez.Adapter1)")
    })?;

    let adapter_proxy = zbus::Proxy::new(&conn, BLUEZ_SERVICE, adapter_path, ADAPTER_IFACE).await?;
    let _ = tokio::time::timeout(
        GATT_DISCOVERY_TIMEOUT,
        adapter_proxy.call::<_, _, ()>("StartDiscovery", &()),
    )
    .await;

    tokio::time::sleep(Duration::from_secs(seconds.clamp(1, 30))).await;

    let _ = tokio::time::timeout(
        GATT_DISCOVERY_TIMEOUT,
        adapter_proxy.call::<_, _, ()>("StopDiscovery", &()),
    )
    .await;
    let objects = obj_mgr.get_managed_objects().await?;
    let mut devices = extract_relevant_devices(&objects);
    devices.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| b.is_ftms.cmp(&a.is_ftms))
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(devices)
}

pub(super) async fn ble_supervisor_loop(
    state: Arc<RwLock<BleSharedState>>,
    scan_notify: Arc<Notify>,
    control_epoch: Arc<AtomicU64>,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    let mut backoff_s = 2u64;
    loop {
        if *shutdown_rx.borrow() {
            clear_all_ble_state(&state).await;
            break;
        }
        let conn = match Connection::system().await {
            Ok(c) => c,
            Err(err) => {
                tracing::warn!(error = %err, backoff_s, "System D-Bus unavailable for BLE transport");
                clear_all_ble_state(&state).await;
                if sleep_or_shutdown(Duration::from_secs(backoff_s), &mut shutdown_rx).await {
                    break;
                }
                backoff_s = (backoff_s * 2).min(15);
                continue;
            }
        };

        let mut healthy = false;
        if let Err(err) = run_ble_session(
            &conn,
            &state,
            &scan_notify,
            &control_epoch,
            &mut shutdown_rx,
            &mut healthy,
        )
        .await
        {
            tracing::warn!(error = %err, backoff_s, "BLE supervisor cycle error");
            clear_all_ble_state(&state).await;
            if healthy {
                backoff_s = 2;
            }
            if sleep_or_shutdown(Duration::from_secs(backoff_s), &mut shutdown_rx).await {
                break;
            }
            backoff_s = (backoff_s * 2).min(15);
        } else {
            backoff_s = 2;
        }
    }
    clear_all_ble_state(&state).await;
}

fn device_bool_prop_in_objects(
    objects: &zbus::fdo::ManagedObjects,
    device_path: Option<&str>,
    prop_name: &str,
) -> bool {
    let Some(path_str) = device_path else {
        return false;
    };
    let Ok(obj_path) = OwnedObjectPath::try_from(path_str) else {
        return false;
    };
    let Ok(dev_iface) = zbus::names::InterfaceName::try_from(DEVICE_IFACE) else {
        return false;
    };
    objects
        .get(&obj_path)
        .and_then(|ifaces| ifaces.get(&dev_iface))
        .and_then(|props| props.get(prop_name))
        .and_then(|v| bool::try_from(v).ok())
        .unwrap_or(false)
}

fn battery_percentage_in_objects(
    objects: &zbus::fdo::ManagedObjects,
    device_path: Option<&str>,
) -> Option<u8> {
    let path_str = device_path?;
    let obj_path = OwnedObjectPath::try_from(path_str).ok()?;
    let battery_iface = zbus::names::InterfaceName::try_from(BATTERY_IFACE).ok()?;
    let percentage = objects
        .get(&obj_path)?
        .get(&battery_iface)?
        .get("Percentage")?
        .downcast_ref::<u8>()
        .ok();
    percentage.map(|value| value.min(100))
}

fn is_adapter_powered_in_objects(
    objects: &zbus::fdo::ManagedObjects,
    adapter_path: &OwnedObjectPath,
) -> bool {
    let Ok(adapter_iface) = zbus::names::InterfaceName::try_from(ADAPTER_IFACE) else {
        return false;
    };
    objects
        .get(adapter_path)
        .and_then(|ifaces| ifaces.get(&adapter_iface))
        .and_then(|props| props.get("Powered"))
        .and_then(|v| bool::try_from(v).ok())
        .unwrap_or(false)
}

async fn get_managed_objects_bounded(
    obj_mgr: &ObjectManagerProxy<'_>,
) -> anyhow::Result<zbus::fdo::ManagedObjects> {
    tokio::time::timeout(Duration::from_secs(10), obj_mgr.get_managed_objects())
        .await
        .map_err(|_| anyhow::anyhow!("BlueZ GetManagedObjects timed out after 10s"))?
        .map_err(Into::into)
}

async fn run_ble_session(
    conn: &Connection,
    state: &Arc<RwLock<BleSharedState>>,
    scan_notify: &Arc<Notify>,
    control_epoch: &Arc<AtomicU64>,
    shutdown_rx: &mut watch::Receiver<bool>,
    healthy: &mut bool,
) -> anyhow::Result<()> {
    let obj_mgr = ObjectManagerProxy::builder(conn)
        .destination(BLUEZ_SERVICE)?
        .path("/")?
        .build()
        .await?;

    let mut cycle: u32 = 0;
    let mut manual_scan_requested = false;
    let mut next_discovery_at = Instant::now();
    let mut adapter_recovery_until: Option<Instant> = None;
    let mut adapter_stable = false;
    let mut adapter_was_powered: Option<bool> = None;
    let mut reconnect_backoff: HashMap<String, DeviceReconnectBackoff> = HashMap::new();

    loop {
        if *shutdown_rx.borrow() {
            return Ok(());
        }
        let mut objects = get_managed_objects_bounded(&obj_mgr).await?;
        *healthy = true;
        let Some(adapter_path) = find_first_adapter(&objects) else {
            tracing::debug!("No BlueZ adapter available yet");
            clear_all_ble_state(state).await;
            adapter_stable = false;
            adapter_recovery_until = None;
            if sleep_or_shutdown(Duration::from_secs(5), shutdown_rx).await {
                return Ok(());
            }
            continue;
        };
        let now = Instant::now();
        let adapter_powered = is_adapter_powered_in_objects(&objects, &adapter_path);
        if !adapter_powered {
            if adapter_was_powered != Some(false) {
                reconnect_backoff.clear();
            }
            clear_all_ble_state(state).await;
            adapter_was_powered = Some(false);
            adapter_stable = false;
            adapter_recovery_until = None;
            if sleep_or_shutdown(Duration::from_secs(1), shutdown_rx).await {
                return Ok(());
            }
            continue;
        }
        if adapter_was_powered != Some(true) {
            reconnect_backoff.clear();
        }
        adapter_was_powered = Some(true);
        if !adapter_stable {
            if let Some(recovery_until) = adapter_recovery_until {
                if now < recovery_until {
                    if sleep_or_shutdown(Duration::from_secs(1), shutdown_rx).await {
                        return Ok(());
                    }
                    continue;
                }
                adapter_stable = true;
                adapter_recovery_until = None;
            } else {
                adapter_recovery_until = Some(now + Duration::from_secs(5));
                if sleep_or_shutdown(Duration::from_secs(1), shutdown_rx).await {
                    return Ok(());
                }
                continue;
            }
        }

        // Reconcile actual BlueZ connection state on every cycle so disconnects are detected immediately
        let (need_trainer, need_hr) = {
            let mut guard = state.write().await;
            if let Some(percentage) =
                battery_percentage_in_objects(&objects, guard.hr_device_path.as_deref())
            {
                guard.live_stream.battery_pct = Some(percentage);
            }
            if guard.trainer_connected
                && !device_bool_prop_in_objects(
                    &objects,
                    guard.trainer_device_path.as_deref(),
                    "Connected",
                )
            {
                tracing::info!("FTMS trainer disconnected in BlueZ");
                let device_path = guard.trainer_device_path.clone();
                clear_device_subscriptions(&mut guard, device_path.as_deref(), true);
                clear_trainer_state(&mut guard);
            }
            if guard.hr_phase != HrConnectionPhase::Disconnected
                && (!device_bool_prop_in_objects(
                    &objects,
                    guard.hr_device_path.as_deref(),
                    "Connected",
                ) || !device_bool_prop_in_objects(
                    &objects,
                    guard.hr_device_path.as_deref(),
                    "ServicesResolved",
                ))
            {
                tracing::info!(
                    device_connected = device_bool_prop_in_objects(
                        &objects,
                        guard.hr_device_path.as_deref(),
                        "Connected"
                    ),
                    gatt_resolved = device_bool_prop_in_objects(
                        &objects,
                        guard.hr_device_path.as_deref(),
                        "ServicesResolved"
                    ),
                    "BLE Heart Rate GATT readiness lost"
                );
                let device_path = guard.hr_device_path.clone();
                clear_device_subscriptions(&mut guard, device_path.as_deref(), false);
                clear_hr_state(&mut guard);
            }
            (
                !guard.trainer_connected,
                guard.hr_phase == HrConnectionPhase::Disconnected,
            )
        };

        let hr_watchdog = {
            let guard = state.read().await;
            guard.hr_watchdog_reason(Instant::now()).map(|reason| {
                (
                    reason,
                    guard.hr_device_path.clone(),
                    guard.hr_device_address.clone(),
                )
            })
        };
        if let Some((reason, device_path, device_address)) = hr_watchdog {
            tracing::warn!(
                reason = ?reason,
                "Heart Rate GATT watchdog recovery triggered"
            );
            {
                let mut guard = state.write().await;
                clear_device_subscriptions(&mut guard, device_path.as_deref(), false);
                clear_hr_state(&mut guard);
            }
            if let Some(path) = device_path
                && let Ok(dev_proxy) =
                    zbus::Proxy::new(conn, BLUEZ_SERVICE, path.as_str(), DEVICE_IFACE).await
            {
                let _ = tokio::time::timeout(
                    Duration::from_secs(3),
                    dev_proxy.call::<_, _, ()>("Disconnect", &()),
                )
                .await;
            }
            if let Some(reconnect_key) = device_address.filter(|key| !key.is_empty()) {
                reconnect_backoff
                    .entry(reconnect_key)
                    .or_default()
                    .record_failure(Instant::now());
            }
        }

        if need_trainer || need_hr {
            let known_before = extract_relevant_devices(&objects);
            let missing_trainer =
                need_trainer && !known_before.iter().any(|d| d.is_ftms || d.is_cps);
            let missing_hr = need_hr && !known_before.iter().any(|d| d.is_hr);
            let run_discovery = manual_scan_requested
                || missing_trainer
                || missing_hr
                || (cycle.is_multiple_of(8) && (need_trainer || need_hr));
            manual_scan_requested = false;

            if run_discovery
                && Instant::now() >= next_discovery_at
                && let Ok(adapter) =
                    zbus::Proxy::new(conn, BLUEZ_SERVICE, adapter_path.clone(), ADAPTER_IFACE).await
            {
                next_discovery_at = Instant::now() + DISCOVERY_INTERVAL;
                let discovery_started = matches!(
                    tokio::time::timeout(
                        GATT_DISCOVERY_TIMEOUT,
                        adapter.call::<_, _, ()>("StartDiscovery", &()),
                    )
                    .await,
                    Ok(Ok(()))
                );
                if sleep_or_shutdown(Duration::from_secs(3), shutdown_rx).await {
                    if discovery_started {
                        let _ = tokio::time::timeout(
                            GATT_DISCOVERY_TIMEOUT,
                            adapter.call::<_, _, ()>("StopDiscovery", &()),
                        )
                        .await;
                    }
                    return Ok(());
                }
                // Stop discovery before initiating GATT connections to avoid BlueZ
                // le-connection-abort-by-local / InProgress errors on combo BT adapters.
                if discovery_started {
                    let _ = tokio::time::timeout(
                        GATT_DISCOVERY_TIMEOUT,
                        adapter.call::<_, _, ()>("StopDiscovery", &()),
                    )
                    .await;
                }
                objects = get_managed_objects_bounded(&obj_mgr).await?;
            }

            let mut candidates = extract_relevant_devices(&objects);
            candidates.sort_by(|a, b| b.is_ftms.cmp(&a.is_ftms).then_with(|| a.name.cmp(&b.name)));
            for dev in candidates {
                if *shutdown_rx.borrow() {
                    return Ok(());
                }
                let (still_need_trainer, still_need_hr) = {
                    let guard = state.read().await;
                    (
                        !guard.trainer_connected,
                        guard.hr_phase == HrConnectionPhase::Disconnected,
                    )
                };
                let want_trainer = still_need_trainer && (dev.is_ftms || dev.is_cps);
                let want_hr = still_need_hr && dev.is_hr;
                if !want_trainer && !want_hr {
                    continue;
                }
                let reconnect_key = if dev.address.is_empty() {
                    dev.object_path.clone()
                } else {
                    dev.address.clone()
                };
                let retry_ready = reconnect_backoff
                    .entry(reconnect_key.clone())
                    .or_default()
                    .is_ready(Instant::now());
                if !retry_ready {
                    continue;
                }
                if let Err(err) = ensure_device_connected(conn, &dev).await {
                    let retry_delay = reconnect_backoff
                        .entry(reconnect_key.clone())
                        .or_default()
                        .record_failure(Instant::now());
                    tracing::warn!(
                        device = %dev.name,
                        address = %dev.address,
                        error = %err,
                        retry_in_s = retry_delay.as_secs(),
                        "BLE connect failed"
                    );
                    continue;
                }
                reconnect_backoff
                    .entry(reconnect_key)
                    .or_default()
                    .record_success();
                let post_connect_objects = get_managed_objects_bounded(&obj_mgr).await?;
                bind_device_characteristics(
                    conn,
                    &dev,
                    &post_connect_objects,
                    state,
                    control_epoch,
                    want_trainer,
                    want_hr,
                )
                .await;
            }
        }

        cycle = cycle.wrapping_add(1);
        tokio::select! {
            changed = shutdown_rx.changed() => {
                if changed.is_err() || *shutdown_rx.borrow() {
                    return Ok(());
                }
            }
            _ = scan_notify.notified() => {
                tracing::info!("Manual BLE sensor rescan requested");
                manual_scan_requested = true;
                next_discovery_at = Instant::now();
                reconnect_backoff.clear();
            }
            _ = tokio::time::sleep(Duration::from_secs(5)) => {}
        }
    }
}

async fn ensure_device_connected(
    conn: &Connection,
    dev: &DiscoveredBleDevice,
) -> anyhow::Result<()> {
    let props = PropertiesProxy::builder(conn)
        .destination(BLUEZ_SERVICE)?
        .path(dev.object_path.as_str())?
        .build()
        .await?;
    let iface_name: zbus::names::InterfaceName<'_> = DEVICE_IFACE.try_into()?;
    let dev_proxy =
        zbus::Proxy::new(conn, BLUEZ_SERVICE, dev.object_path.as_str(), DEVICE_IFACE).await?;

    let already_connected = props
        .get(iface_name.clone(), "Connected")
        .await
        .ok()
        .and_then(|v| bool::try_from(v).ok())
        .unwrap_or(dev.connected);

    if already_connected {
        let resolved = props
            .get(iface_name.clone(), "ServicesResolved")
            .await
            .ok()
            .and_then(|v| bool::try_from(v).ok())
            .unwrap_or(false);
        if resolved {
            return Ok(());
        }
    } else {
        match tokio::time::timeout(
            DEVICE_CONNECT_TIMEOUT,
            dev_proxy.call::<_, _, ()>("Connect", &()),
        )
        .await
        {
            Ok(Ok(())) => {}
            Ok(Err(err)) => anyhow::bail!("Connect failed: {err}"),
            Err(_) => anyhow::bail!("Timed out waiting for BlueZ Connect"),
        }
    }

    let service_deadline = tokio::time::Instant::now() + DEVICE_SERVICES_TIMEOUT;
    loop {
        let is_conn = props
            .get(iface_name.clone(), "Connected")
            .await
            .ok()
            .and_then(|v| bool::try_from(v).ok())
            .unwrap_or(false);
        if !is_conn {
            anyhow::bail!("Device disconnected while resolving GATT services");
        }
        let resolved = props
            .get(iface_name.clone(), "ServicesResolved")
            .await
            .ok()
            .and_then(|v| bool::try_from(v).ok())
            .unwrap_or(false);
        if resolved {
            return Ok(());
        }
        if tokio::time::Instant::now() >= service_deadline {
            let _ = tokio::time::timeout(
                Duration::from_secs(3),
                dev_proxy.call::<_, _, ()>("Disconnect", &()),
            )
            .await;
            anyhow::bail!("Timed out waiting for BlueZ ServicesResolved=true");
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

async fn bind_device_characteristics(
    conn: &Connection,
    dev: &DiscoveredBleDevice,
    objects: &zbus::fdo::ManagedObjects,
    state: &Arc<RwLock<BleSharedState>>,
    control_epoch: &Arc<AtomicU64>,
    want_trainer: bool,
    want_hr: bool,
) {
    let chars = find_device_characteristics(objects, &dev.object_path);

    if want_trainer && (dev.is_ftms || dev.is_cps) {
        if dev.is_ftms
            && let Some(cp_path) = chars.get(FTMS_CONTROL_POINT_UUID)
        {
            let mut cp_ok = false;
            if let Ok(cp_proxy) =
                zbus::Proxy::new(conn, BLUEZ_SERVICE, cp_path.clone(), GATT_CHAR_IFACE).await
            {
                let _ = tokio::time::timeout(
                    GATT_NOTIFY_TIMEOUT,
                    cp_proxy.call::<_, _, ()>("StartNotify", &()),
                )
                .await;
            }
            // Only send Request Control (0x00) on bind/reconnect; never send unsolicited
            // Start/Resume (0x07) here — WorkoutEngine explicitly invokes start_or_resume()
            // only when transitioning into Running or re-syncing an active Running workout.
            if let Ok(req) = encode_request_control() {
                cp_ok = gatt_write_value(conn, cp_path, &req).await.is_ok();
            }
            let mut guard = state.write().await;
            guard.control_point = Some((conn.clone(), cp_path.clone()));
            guard.trainer_connected = true;
            guard.trainer_device_path = Some(dev.object_path.clone());
            control_epoch.fetch_add(1, Ordering::Release);
            tracing::info!(
                device = %dev.name,
                address = %dev.address,
                control_acquired = cp_ok,
                "Connected FTMS trainer control point"
            );
        }

        if let Some(ibd_path) = chars.get(FTMS_INDOOR_BIKE_DATA_UUID) {
            spawn_notify_listener(
                conn.clone(),
                ibd_path.clone(),
                dev.object_path.clone(),
                dev.name.clone(),
                NotifyKind::FtmsIndoorBike,
                Arc::clone(state),
            )
            .await;
        } else if let Some(cps_path) = chars.get(CYCLING_POWER_MEASUREMENT_UUID) {
            spawn_notify_listener(
                conn.clone(),
                cps_path.clone(),
                dev.object_path.clone(),
                dev.name.clone(),
                NotifyKind::CyclingPower,
                Arc::clone(state),
            )
            .await;
        }
    }

    if want_hr && dev.is_hr {
        if let Some(hr_path) = chars.get(HR_MEASUREMENT_UUID) {
            let now = Instant::now();
            {
                let mut guard = state.write().await;
                guard.hr_phase = HrConnectionPhase::Resolving;
                guard.hr_device_path = Some(dev.object_path.clone());
                guard.hr_device_address = Some(dev.address.clone());
                guard.hr_subscription_started_at = Some(now);
                guard.hr_last_seen = None;
                guard.sample.hr_bpm = None;
            }
            spawn_notify_listener(
                conn.clone(),
                hr_path.clone(),
                dev.object_path.clone(),
                dev.name.clone(),
                NotifyKind::HeartRate,
                Arc::clone(state),
            )
            .await;

            // Only bind Polar PMD & Battery listeners when HR measurement is present.
            if let (Some(control_path), Some(data_path)) =
                (chars.get(PMD_CONTROL_POINT_UUID), chars.get(PMD_DATA_UUID))
            {
                let mut guard = state.write().await;
                guard.pmd_control_point = Some((conn.clone(), control_path.clone()));
                guard.pmd_data_path = Some(data_path.clone());
            }
            if let Some(control_path) = chars.get(PMD_CONTROL_POINT_UUID) {
                spawn_pmd_control_listener(conn.clone(), control_path.clone(), Arc::clone(state))
                    .await;
            }
            if let Some(data_path) = chars.get(PMD_DATA_UUID) {
                spawn_pmd_data_listener(conn.clone(), data_path.clone(), Arc::clone(state)).await;
            }
            if let Some(battery_path) = chars.get(BATTERY_LEVEL_UUID) {
                spawn_battery_listener(conn.clone(), battery_path.clone(), Arc::clone(state)).await;
            }
        } else {
            let mut guard = state.write().await;
            clear_hr_state(&mut guard);
            tracing::warn!(
                device = %dev.name,
                address = %dev.address,
                "Heart Rate GATT characteristic missing after resolved connection"
            );
        }
    }
}

async fn spawn_notify_listener(
    conn: Connection,
    char_path: OwnedObjectPath,
    device_path: String,
    device_name: String,
    kind: NotifyKind,
    state: Arc<RwLock<BleSharedState>>,
) {
    let key = char_path.as_str().to_string();
    let mut guard = state.write().await;
    if guard.subscribed_chars.contains_key(&key) {
        return;
    }

    guard.next_subscription_id = guard.next_subscription_id.wrapping_add(1);
    let subscription_id = guard.next_subscription_id;
    let listener_state = Arc::clone(&state);
    let listener_key = key.clone();
    let handle = tokio::spawn(async move {
        if let Err(err) = run_notify_listener(
            &conn,
            &char_path,
            &device_path,
            &device_name,
            kind,
            &listener_state,
        )
        .await
        {
            tracing::warn!(
                device = %device_name,
                characteristic = %listener_key,
                error = %err,
                "BLE GATT notify stream ended"
            );
        }
        let mut guard = listener_state.write().await;
        let is_current = guard
            .subscribed_chars
            .get(&listener_key)
            .is_some_and(|subscription| subscription.id == subscription_id);
        if !is_current {
            return;
        }
        guard.subscribed_chars.remove(&listener_key);
        if kind.is_trainer() {
            clear_trainer_state(&mut guard);
        } else if kind == NotifyKind::HeartRate {
            clear_hr_state(&mut guard);
        }
    });
    guard.subscribed_chars.insert(
        key,
        NotifySubscription {
            id: subscription_id,
            kind,
            abort_handle: handle.abort_handle(),
        },
    );
}

async fn apply_notify_bytes(
    state: &Arc<RwLock<BleSharedState>>,
    kind: NotifyKind,
    bytes: &[u8],
    logged_first: &mut bool,
    device_name: &str,
) {
    let mut guard = state.write().await;
    apply_notify_bytes_to_state(
        &mut guard,
        kind,
        bytes,
        logged_first,
        device_name,
        Instant::now(),
    );
}

async fn run_notify_listener(
    conn: &Connection,
    char_path: &OwnedObjectPath,
    device_path: &str,
    device_name: &str,
    kind: NotifyKind,
    state: &Arc<RwLock<BleSharedState>>,
) -> anyhow::Result<()> {
    let props = PropertiesProxy::builder(conn)
        .destination(BLUEZ_SERVICE)?
        .path(char_path.clone())?
        .build()
        .await?;
    let mut stream = props.receive_properties_changed().await?;

    let char_proxy =
        zbus::Proxy::new(conn, BLUEZ_SERVICE, char_path.clone(), GATT_CHAR_IFACE).await?;
    tokio::time::timeout(
        GATT_NOTIFY_TIMEOUT,
        char_proxy.call::<_, _, ()>("StartNotify", &()),
    )
    .await
    .map_err(|_| anyhow::anyhow!("Timed out calling StartNotify"))??;

    {
        let mut guard = state.write().await;
        if kind.is_trainer() {
            guard.trainer_connected = true;
            guard.trainer_device_path = Some(device_path.to_string());
            guard.trainer_last_seen = Some(Instant::now());
        } else {
            guard.hr_phase = HrConnectionPhase::Subscribed;
            guard.hr_device_path = Some(device_path.to_string());
            guard.hr_subscription_started_at = Some(Instant::now());
            guard.hr_last_seen = None;
        }
    }
    tracing::info!(
        device = %device_name,
        characteristic = %char_path.as_str(),
        "Subscribed BLE GATT notifications"
    );

    let mut logged_first = false;
    if let Ok(char_iface) = zbus::names::InterfaceName::try_from(GATT_CHAR_IFACE)
        && let Ok(initial_val) = props.get(char_iface, "Value").await
    {
        let initial_bytes = extract_byte_array(&Value::from(initial_val));
        if !initial_bytes.is_empty() {
            apply_notify_bytes(state, kind, &initial_bytes, &mut logged_first, device_name).await;
        }
    }

    while let Some(signal) = stream.next().await {
        let Ok(args) = signal.args() else {
            continue;
        };
        let changed = args.changed_properties();
        let Some(val) = changed.get("Value") else {
            continue;
        };
        let bytes = extract_byte_array(val);
        if bytes.is_empty() {
            continue;
        }
        apply_notify_bytes(state, kind, &bytes, &mut logged_first, device_name).await;
    }

    Ok(())
}

pub(super) async fn gatt_write_value(
    conn: &Connection,
    char_path: &OwnedObjectPath,
    payload: &[u8],
) -> anyhow::Result<()> {
    let char_proxy =
        zbus::Proxy::new(conn, BLUEZ_SERVICE, char_path.clone(), GATT_CHAR_IFACE).await?;
    let mut options: HashMap<&str, Value<'_>> = HashMap::new();
    options.insert("type", Value::from("request"));
    tokio::time::timeout(
        Duration::from_secs(2),
        char_proxy.call::<_, _, ()>("WriteValue", &(payload, options)),
    )
    .await??;
    Ok(())
}

fn find_first_adapter(objects: &zbus::fdo::ManagedObjects) -> Option<OwnedObjectPath> {
    let iface: zbus::names::InterfaceName<'_> = ADAPTER_IFACE.try_into().ok()?;
    objects
        .iter()
        .find(|(_, ifaces)| ifaces.contains_key(&iface))
        .map(|(path, _)| path.clone())
}

fn extract_relevant_devices(objects: &zbus::fdo::ManagedObjects) -> Vec<DiscoveredBleDevice> {
    let Ok(dev_iface) = zbus::names::InterfaceName::try_from(DEVICE_IFACE) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for (path, ifaces) in objects {
        let Some(props) = ifaces.get(&dev_iface) else {
            continue;
        };
        let uuids = extract_string_array(props.get("UUIDs"))
            .into_iter()
            .map(|u| u.to_ascii_lowercase())
            .collect::<Vec<_>>();
        let is_ftms = uuids.iter().any(|u| u == FTMS_SERVICE_UUID);
        let is_cps = uuids.iter().any(|u| u == CYCLING_POWER_SERVICE_UUID);
        let is_hr = uuids.iter().any(|u| u == HR_SERVICE_UUID);
        if !is_ftms && !is_cps && !is_hr {
            continue;
        }

        let address = extract_string(props.get("Address")).unwrap_or_default();
        let name = extract_string(props.get("Name"))
            .or_else(|| extract_string(props.get("Alias")))
            .unwrap_or_else(|| address.clone());
        let connected = props
            .get("Connected")
            .and_then(|v| bool::try_from(v).ok())
            .unwrap_or(false);

        out.push(DiscoveredBleDevice {
            object_path: path.as_str().to_string(),
            address,
            name,
            connected,
            is_ftms,
            is_cps,
            is_hr,
        });
    }
    out
}

fn find_device_characteristics(
    objects: &zbus::fdo::ManagedObjects,
    device_path: &str,
) -> HashMap<String, OwnedObjectPath> {
    let mut map = HashMap::new();
    let Ok(char_iface) = zbus::names::InterfaceName::try_from(GATT_CHAR_IFACE) else {
        return map;
    };

    let prefix = format!("{device_path}/");
    for (path, ifaces) in objects {
        if !path.as_str().starts_with(&prefix) {
            continue;
        }
        let Some(props) = ifaces.get(&char_iface) else {
            continue;
        };
        if let Some(uuid) = extract_string(props.get("UUID")) {
            map.insert(uuid.to_ascii_lowercase(), path.clone());
        }
    }
    map
}

fn extract_string(val: Option<&OwnedValue>) -> Option<String> {
    let v = val?;
    let s: &str = v.downcast_ref().ok()?;
    Some(s.to_string())
}

fn extract_string_array(val: Option<&OwnedValue>) -> Vec<String> {
    let Some(v) = val else {
        return Vec::new();
    };
    Vec::<String>::try_from(v.clone()).unwrap_or_default()
}

pub(super) fn extract_byte_array(val: &Value<'_>) -> Vec<u8> {
    match val {
        Value::Array(arr) => arr
            .iter()
            .filter_map(|item| match item {
                Value::U8(b) => Some(*b),
                _ => None,
            })
            .collect(),
        Value::Value(inner) => extract_byte_array(inner),
        _ => Vec::new(),
    }
}
