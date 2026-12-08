import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { BridgeCommand } from "@paincave/contracts";

import { useOptionalSharedBridge } from "../../bridge/BridgeContext";
import { useBridgeClient } from "../../bridge/useBridgeClient";
import { PageHeader } from "../../components/PageHeader";
import { SafeLink } from "../../components/SafeLink";
import { LiveSensorCharts } from "./LiveSensorCharts";
import { MeasurementControls } from "./MeasurementControls";
import {
  buildPolarHrvPayload,
  createPolarHrvAttemptKey,
  polarHrvAttemptKeyId,
  savePolarHrv,
  type HrvMeasurementStatusLike,
  type LiveStreamStatusLike,
  type PolarHrvSavePayload,
} from "./polarHrv";

interface MeasurementsSnapshotLike {
  telemetry?: {
    sensors?: {
      hrv?: HrvMeasurementStatusLike;
      live_stream?: LiveStreamStatusLike;
    };
  } | null;
  hrv_measurement?: HrvMeasurementStatusLike;
  live_stream?: LiveStreamStatusLike;
  sensors?: {
    hrv?: HrvMeasurementStatusLike;
    live_stream?: LiveStreamStatusLike;
  };
}

export interface MeasurementsBridgeLike {
  snapshot?: MeasurementsSnapshotLike;
  connected?: boolean;
  send?: (command: BridgeCommand) => boolean;
  sendCommand?: (command: BridgeCommand) => boolean;
}

export interface MeasurementsPageProps {
  authenticated?: boolean;
  bridgeUrl?: string;
  bridge?: MeasurementsBridgeLike | null;
  hrvStatus?: HrvMeasurementStatusLike | null;
  hrvMeasurement?: HrvMeasurementStatusLike | null;
  initialStatus?: HrvMeasurementStatusLike | null;
  liveStreamStatus?: LiveStreamStatusLike | null;
  initialLiveStream?: LiveStreamStatusLike | null;
  startedAtUtc?: string | null;
  onSavePolarHrv?: (payload: PolarHrvSavePayload) => Promise<unknown>;
  onStartLiveStreams?: (
    streams: Array<"heart_rate" | "rr_intervals" | "ecg" | "accelerometer">,
  ) => void;
  onStopLiveStreams?: (
    streams: Array<"heart_rate" | "rr_intervals" | "ecg" | "accelerometer">,
  ) => void;
  onStartHrvMeasurement?: (durationS: number) => void;
  onCancelHrvMeasurement?: () => void;
}

function idleHrvStatus(): HrvMeasurementStatusLike {
  return {
    phase: "idle",
    elapsed_s: 0,
    remaining_s: 300,
    rr_count: 0,
    rmssd_ms: null,
    average_hr_bpm: null,
  };
}

function idleLiveStatus(): LiveStreamStatusLike {
  return {
    hr_running: false,
    rr_running: false,
    ecg_running: false,
    acc_running: false,
    battery_pct: null,
    recent_hr_bpm: [],
    recent_rr_ms: [],
    recent_ecg_uv: [],
    recent_acc: [],
  };
}

export function MeasurementsPage({
  authenticated = true,
  bridgeUrl,
  bridge,
  hrvStatus,
  hrvMeasurement,
  initialStatus,
  liveStreamStatus,
  initialLiveStream,
  startedAtUtc,
  onSavePolarHrv,
  onStartLiveStreams,
  onStopLiveStreams,
  onStartHrvMeasurement,
  onCancelHrvMeasurement,
}: MeasurementsPageProps) {
  const { t } = useTranslation();
  const sharedBridge = useOptionalSharedBridge();
  const fallbackBridge = useBridgeClient({
    authenticated: bridge || sharedBridge ? false : authenticated,
    url: bridgeUrl,
  });
  const activeBridge: MeasurementsBridgeLike =
    bridge ?? (sharedBridge as MeasurementsBridgeLike | null) ?? fallbackBridge;

  const snapshot = activeBridge.snapshot;
  const sensors = snapshot?.sensors;
  const telemetrySensors = snapshot?.telemetry?.sensors;
  const resolvedHrv =
    initialStatus ??
    hrvStatus ??
    hrvMeasurement ??
    snapshot?.hrv_measurement ??
    sensors?.hrv ??
    telemetrySensors?.hrv ??
    idleHrvStatus();
  const resolvedLive =
    initialLiveStream ??
    liveStreamStatus ??
    snapshot?.live_stream ??
    sensors?.live_stream ??
    telemetrySensors?.live_stream ??
    idleLiveStatus();

  const [durationS, setDurationS] = useState(300);
  const [heartRate, setHeartRate] = useState(true);
  const [rrIntervals, setRrIntervals] = useState(true);
  const [ecg, setEcg] = useState(true);
  const [accelerometer, setAccelerometer] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [saved, setSaved] = useState(false);
  const attemptedKeysRef = useRef<Set<string>>(new Set<string>());
  const startedAtRef = useRef<string | null>(startedAtUtc ?? null);
  const lastPayloadRef = useRef<PolarHrvSavePayload | null>(null);

  const sendCommand = (command: BridgeCommand): boolean => {
    if (activeBridge.sendCommand) {
      return activeBridge.sendCommand(command);
    }
    return activeBridge.send ? activeBridge.send(command) : false;
  };

  const savePayload = async (payload: PolarHrvSavePayload): Promise<void> => {
    lastPayloadRef.current = payload;
    setSaving(true);
    setSaveError(null);
    setSaved(false);
    try {
      if (onSavePolarHrv) {
        await onSavePolarHrv(payload);
      } else {
        await savePolarHrv(payload);
      }
      setSaved(true);
    } catch {
      setSaveError(t("measurements.save_failed"));
    } finally {
      setSaving(false);
    }
  };

  useEffect(() => {
    const status = resolvedHrv;
    if (
      status.phase !== "complete" ||
      typeof status.rmssd_ms !== "number" ||
      !Number.isFinite(status.rmssd_ms) ||
      (status.rr_count ?? 0) <= 0
    ) {
      return;
    }
    if (!startedAtRef.current) {
      startedAtRef.current = status.started_at_utc ?? new Date().toISOString();
    }
    const key = createPolarHrvAttemptKey(
      startedAtRef.current,
      status.rr_count ?? 0,
    );
    const keyId = polarHrvAttemptKeyId(key);
    if (attemptedKeysRef.current.has(keyId)) return;
    attemptedKeysRef.current.add(keyId);
    const payload = buildPolarHrvPayload(status);
    void savePayload(payload);
  }, [
    onSavePolarHrv,
    resolvedHrv.average_hr_bpm,
    resolvedHrv.elapsed_s,
    resolvedHrv.phase,
    resolvedHrv.rmssd_ms,
    resolvedHrv.rr_count,
    resolvedHrv.started_at_utc,
  ]);

  const statusPhase = resolvedHrv.phase;
  const statusLabel =
    statusPhase === "measuring"
      ? t("measurements.measuring")
      : statusPhase === "complete"
        ? t("measurements.complete")
        : statusPhase === "cancelled"
          ? t("measurements.cancelled")
          : statusPhase === "insufficient_data"
            ? t("measurements.insufficient")
            : t("measurements.ready");

  return (
    <main className="destination" data-testid="measurements-page">
      <PageHeader
        title={t("pages.measurements.title")}
        subtitle={t("pages.measurements.subtitle")}
        actions={
          <SafeLink
            to="/trends"
            className="btn-secondary inline-flex min-h-9 items-center no-underline"
          >
            {t("nav.trends")} →
          </SafeLink>
        }
      />

      <MeasurementControls
        hrv={resolvedHrv}
        live={resolvedLive}
        statusLabel={statusLabel}
        durationS={durationS}
        heartRate={heartRate}
        rrIntervals={rrIntervals}
        ecg={ecg}
        accelerometer={accelerometer}
        saving={saving}
        saved={saved}
        saveError={saveError}
        onDurationChange={setDurationS}
        onHeartRateChange={setHeartRate}
        onRrIntervalsChange={setRrIntervals}
        onEcgChange={setEcg}
        onAccelerometerChange={setAccelerometer}
        onStartStreams={(streams) => {
          onStartLiveStreams?.(streams);
          sendCommand({ type: "start_live_streams", streams });
        }}
        onStopStreams={(streams) => {
          onStopLiveStreams?.(streams);
          sendCommand({ type: "stop_live_streams", streams });
        }}
        onStartHrv={(duration) => {
          startedAtRef.current = startedAtUtc ?? new Date().toISOString();
          attemptedKeysRef.current.clear();
          setSaveError(null);
          setSaved(false);
          onStartHrvMeasurement?.(duration);
          sendCommand({ type: "start_hrv_measurement", duration_s: duration });
        }}
        onCancelHrv={() => {
          onCancelHrvMeasurement?.();
          sendCommand({ type: "cancel_hrv_measurement" });
        }}
        onRetrySave={() => {
          const payload = lastPayloadRef.current;
          if (payload) void savePayload(payload);
        }}
      />

      <LiveSensorCharts live={resolvedLive} />
    </main>
  );
}
