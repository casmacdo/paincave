import { useState } from "react";
import { useTranslation } from "react-i18next";

import { useOptionalSharedBridge } from "../../bridge/BridgeContext";
import { DEFAULT_BRIDGE_URL } from "../../bridge/useBridgeClient";

const MOCK_BRIDGE_URL = "ws://127.0.0.1:18765/ws";

export function TrainerBridgePanel() {
  const { t } = useTranslation();
  const bridge = useOptionalSharedBridge();
  const [urlInput, setUrlInput] = useState(
    () => bridge?.bridgeUrl ?? DEFAULT_BRIDGE_URL,
  );

  const telemetry = bridge?.snapshot.telemetry ?? null;
  const sensors = telemetry?.sensors ?? null;
  const pendingUploads = telemetry?.pending_uploads ?? 0;

  const applyUrl = (nextUrl: string) => {
    setUrlInput(nextUrl);
    bridge?.setBridgeUrl(nextUrl);
  };

  return (
    <section
      className="grid gap-4"
      data-testid="trainer-bridge-panel"
      aria-label={t("trainer.bridge")}
    >
      <div className="pc-card grid gap-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h2 className="pc-h2">{t("trainer.bridge")}</h2>
            <p className="pc-subtitle">{t("trainer.bridge_subtitle")}</p>
          </div>
          <span
            className={
              bridge?.connected ? "pc-pill pc-pill-green" : "pc-pill pc-pill-red"
            }
          >
            <span
              className={
                bridge?.connected ? "pc-dot pc-dot-online" : "pc-dot pc-dot-offline"
              }
              aria-hidden="true"
            />
            {bridge?.connected ? t("ride.connected") : t("ride.disconnected")}
          </span>
        </div>

        <form
          className="grid gap-3 md:grid-cols-[1fr_auto]"
          onSubmit={(event) => {
            event.preventDefault();
            applyUrl(urlInput);
          }}
        >
          <label className="grid gap-1 text-sm">
            <span className="text-xs font-medium text-[var(--pc-text-muted)]">
              {t("trainer.bridge_url")}
            </span>
            <input
              type="url"
              value={urlInput}
              onChange={(event) => setUrlInput(event.currentTarget.value)}
              className="rounded-lg border border-[var(--pc-border)] bg-[var(--pc-card)] px-3 py-2 text-sm"
            />
          </label>
          <div className="flex flex-wrap items-end gap-2">
            <button type="submit" className="pc-btn pc-btn-primary">
              {t("trainer.bridge_connect")}
            </button>
            <button
              type="button"
              className="pc-btn"
              onClick={() => bridge?.retryConnection()}
            >
              {t("trainer.bridge_reconnect")}
            </button>
          </div>
        </form>

        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            className="pc-btn pc-btn-sm"
            onClick={() => applyUrl(DEFAULT_BRIDGE_URL)}
          >
            {t("trainer.preset_ble")}
          </button>
          <button
            type="button"
            className="pc-btn pc-btn-sm"
            onClick={() => applyUrl(MOCK_BRIDGE_URL)}
          >
            {t("trainer.preset_mock")}
          </button>
          <button
            type="button"
            className="pc-btn pc-btn-sm"
            disabled={!bridge?.connected}
            onClick={() => bridge?.send({ type: "scan_sensors" })}
          >
            {t("trainer.scan_sensors")}
          </button>
          {pendingUploads > 0 ? (
            <button
              type="button"
              className="pc-btn pc-btn-sm"
              disabled={!bridge?.connected}
              onClick={() => bridge?.send({ type: "retry_uploads" })}
            >
              {t("trainer.retry_uploads", { count: pendingUploads })}
            </button>
          ) : null}
        </div>
      </div>

      <div className="grid gap-3 md:grid-cols-3">
        <article className="pc-card">
          <p className="pc-hud-label">{t("trainer.sensor_trainer")}</p>
          <p className="mt-1 text-base font-semibold">
            {sensors?.trainer === "connected"
              ? t("trainer.sensor_ready")
              : t("trainer.sensor_waiting")}
          </p>
        </article>
        <article className="pc-card">
          <p className="pc-hud-label">{t("trainer.sensor_hr")}</p>
          <p className="mt-1 text-base font-semibold">
            {sensors?.hr === "connected"
              ? t("trainer.sensor_ready")
              : t("trainer.sensor_waiting")}
          </p>
          {typeof sensors?.live_stream?.battery_pct === "number" ? (
            <p className="pc-hud-sub">
              {t("trainer.battery", { pct: sensors.live_stream.battery_pct })}
            </p>
          ) : null}
        </article>
        <article className="pc-card">
          <p className="pc-hud-label">{t("trainer.pending_uploads")}</p>
          <p className="mt-1 text-base font-semibold tabular-nums">
            {pendingUploads}
          </p>
        </article>
      </div>
    </section>
  );
}
