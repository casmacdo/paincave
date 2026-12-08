import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { isRateLimitedError } from "../../lib/api";
import {
  connectGarmin,
  disconnectGarmin,
  disconnectStrava,
  garminRetryDelayMs,
  getGarminStatus,
  getStravaStatus,
  rebuildPmc,
  syncGarminPage,
  type GarminStatus,
  type GarminSyncResult,
  type StravaStatus,
} from "./settingsApi";

const MAX_GARMIN_PAGES = 10;
const MAX_GARMIN_RETRIES = 3;

export interface IntegrationsSectionProps {
  onLoadGarmin?: () => Promise<GarminStatus>;
  onLoadStrava?: () => Promise<StravaStatus>;
  onConnectGarmin?: (apiKey: string) => Promise<GarminStatus>;
  onDisconnectGarmin?: () => Promise<void>;
  onDisconnectStrava?: () => Promise<void>;
  onSyncGarmin?: () => Promise<GarminSyncResult>;
}

export function IntegrationsSection({
  onLoadGarmin,
  onLoadStrava,
  onConnectGarmin,
  onDisconnectGarmin,
  onDisconnectStrava,
  onSyncGarmin,
}: IntegrationsSectionProps) {
  const { t } = useTranslation();
  const [garmin, setGarmin] = useState<GarminStatus | null>(null);
  const [strava, setStrava] = useState<StravaStatus | null>(null);
  const [apiKey, setApiKey] = useState("");
  const [syncDays, setSyncDays] = useState(30);
  const [syncing, setSyncing] = useState(false);
  const [rebuildingPmc, setRebuildingPmc] = useState(false);
  const [confirmDisconnect, setConfirmDisconnect] = useState<
    "garmin" | "strava" | null
  >(null);
  const [statusKey, setStatusKey] = useState<string | null>(null);
  const [errorKey, setErrorKey] = useState<string | null>(null);
  const [remaining, setRemaining] = useState<number | null>(null);
  const [importedCount, setImportedCount] = useState(0);
  const retryTimerRef = useRef<number | null>(null);
  const cancelledRef = useRef(false);
  const pageCountRef = useRef(0);
  const retryCountRef = useRef(0);

  const clearRetryTimer = (): void => {
    if (retryTimerRef.current !== null) {
      window.clearTimeout(retryTimerRef.current);
      retryTimerRef.current = null;
    }
  };

  const refreshGarmin = useCallback(async (): Promise<void> => {
    setErrorKey(null);
    try {
      setGarmin(await (onLoadGarmin ?? getGarminStatus)());
    } catch {
      setErrorKey("settings.integrations.load_failed");
    }
  }, [onLoadGarmin]);

  const refreshStrava = useCallback(async (): Promise<void> => {
    try {
      setStrava(await (onLoadStrava ?? getStravaStatus)());
    } catch {
      setErrorKey("settings.integrations.load_failed");
    }
  }, [onLoadStrava]);

  useEffect(() => {
    void refreshGarmin();
    void refreshStrava();
    return clearRetryTimer;
  }, [refreshGarmin, refreshStrava]);

  const runGarminSync = useCallback(
    async (days: number): Promise<void> => {
      clearRetryTimer();
      if (cancelledRef.current) {
        setSyncing(false);
        return;
      }
      if (pageCountRef.current >= MAX_GARMIN_PAGES) {
        setSyncing(false);
        setStatusKey("settings.integrations.page_limit");
        return;
      }
      setSyncing(true);
      setErrorKey(null);
      try {
        const result = onSyncGarmin
          ? await onSyncGarmin()
          : await syncGarminPage({ days });
        if (cancelledRef.current) {
          setSyncing(false);
          return;
        }
        pageCountRef.current += 1;
        retryCountRef.current = 0;
        setRemaining(result.remaining_activities);
        setImportedCount((c) => c + (result.activities_imported ?? 0));
        if (result.rate_limited) throw new Error("429");
        if (result.has_more && pageCountRef.current < MAX_GARMIN_PAGES) {
          setStatusKey("settings.integrations.sync_more");
          retryTimerRef.current = window.setTimeout(() => {
            void runGarminSync(days);
          }, 500);
          return;
        }
        setStatusKey("settings.integrations.sync_complete");
        setSyncing(false);
      } catch (error) {
        if (
          (error instanceof Error && error.message === "429") ||
          isRateLimitedError(error)
        ) {
          if (retryCountRef.current >= MAX_GARMIN_RETRIES) {
            setSyncing(false);
            setErrorKey("settings.integrations.rate_limited");
            return;
          }
          const delay = garminRetryDelayMs(error, retryCountRef.current);
          retryCountRef.current += 1;
          setStatusKey("settings.integrations.rate_limited");
          retryTimerRef.current = window.setTimeout(() => {
            void runGarminSync(days);
          }, delay);
          return;
        }
        setSyncing(false);
        setErrorKey("settings.integrations.sync_failed");
      }
    },
    [onSyncGarmin],
  );

  const startSync = (): void => {
    cancelledRef.current = false;
    pageCountRef.current = 0;
    retryCountRef.current = 0;
    setRemaining(null);
    setImportedCount(0);
    void runGarminSync(syncDays);
  };

  const cancelSync = (): void => {
    cancelledRef.current = true;
    clearRetryTimer();
    setSyncing(false);
    setStatusKey("settings.integrations.sync_cancelled");
  };

  const handleRebuildPmc = async () => {
    setRebuildingPmc(true);
    setErrorKey(null);
    try {
      await rebuildPmc();
      setStatusKey("settings.integrations.pmc_rebuilt");
    } catch {
      setErrorKey("settings.integrations.sync_failed");
    } finally {
      setRebuildingPmc(false);
    }
  };

  const connectGarminAccount = async (): Promise<void> => {
    setErrorKey(null);
    try {
      setGarmin(await (onConnectGarmin ?? connectGarmin)(apiKey));
      setApiKey("");
      setStatusKey("settings.integrations.connected");
    } catch {
      setErrorKey("settings.integrations.connect_failed");
    }
  };

  const disconnectGarminAccount = async (): Promise<void> => {
    try {
      await (onDisconnectGarmin ?? disconnectGarmin)();
      setConfirmDisconnect(null);
      await refreshGarmin();
      setStatusKey("settings.integrations.disconnected");
    } catch {
      setErrorKey("settings.integrations.disconnect_failed");
    }
  };

  const disconnectStravaAccount = async (): Promise<void> => {
    try {
      await (onDisconnectStrava ?? disconnectStrava)();
      setConfirmDisconnect(null);
      await refreshStrava();
      setStatusKey("settings.integrations.disconnected");
    } catch {
      setErrorKey("settings.integrations.disconnect_failed");
    }
  };

  return (
    <section className="pc-card">
      <div className="flex items-center justify-between gap-3">
        <h2 className="text-base font-semibold text-[var(--pc-text)]">
          {t("settings.integrations.title")}
        </h2>
        <button
          type="button"
          className="btn-secondary min-h-8 px-3 text-xs"
          onClick={() => {
            void refreshGarmin();
            void refreshStrava();
          }}
        >
          {t("common.refresh")}
        </button>
      </div>
      {statusKey ? (
        <p className="mt-3 text-sm text-[var(--pc-accent)]" role="status">
          {t(statusKey)}
        </p>
      ) : null}
      {errorKey ? (
        <p className="mt-3 text-sm text-[var(--pc-rust)]" role="alert">
          {t(errorKey)}
        </p>
      ) : null}

      <div className="mt-4 grid gap-4">
        <article className="grid gap-3 rounded-xl border border-[var(--pc-border)] p-3">
          <div className="flex items-center justify-between">
            <h3 className="text-sm font-semibold">Garmin</h3>
            <span className="pc-pill">
              {garmin?.connected
                ? t("settings.integrations.connected")
                : t("settings.integrations.disconnected")}
            </span>
          </div>

          {garmin?.connected ? (
            <div className="grid gap-2">
              <div className="flex flex-wrap items-center gap-2">
                <select
                  value={syncDays}
                  onChange={(event) => setSyncDays(Number(event.target.value))}
                  className="min-h-9 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-2.5 text-xs"
                  aria-label={t("settings.integrations.backfill_days")}
                >
                  {[7, 30, 90, 365].map((d) => (
                    <option key={d} value={d}>
                      {d} {t("analytics.days")}
                    </option>
                  ))}
                </select>
                <button
                  type="button"
                  className="btn-primary min-h-9 px-3 text-xs"
                  onClick={startSync}
                  disabled={syncing}
                >
                  {syncing
                    ? t("settings.integrations.syncing")
                    : t("settings.integrations.sync")}
                </button>
                {syncing ? (
                  <button
                    type="button"
                    className="btn-secondary min-h-9 px-3 text-xs"
                    onClick={cancelSync}
                  >
                    {t("common.cancel")}
                  </button>
                ) : null}
                <button
                  type="button"
                  className="btn-secondary min-h-9 px-3 text-xs"
                  onClick={() => void handleRebuildPmc()}
                  disabled={rebuildingPmc}
                >
                  {t("settings.integrations.rebuild_pmc")}
                </button>
                {confirmDisconnect === "garmin" ? (
                  <>
                    <button
                      type="button"
                      className="btn-danger min-h-9 px-2.5 text-xs"
                      onClick={() => void disconnectGarminAccount()}
                    >
                      {t("settings.confirm_disconnect")}
                    </button>
                    <button
                      type="button"
                      className="btn-secondary min-h-9 px-2.5 text-xs"
                      onClick={() => setConfirmDisconnect(null)}
                    >
                      {t("common.cancel")}
                    </button>
                  </>
                ) : (
                  <button
                    type="button"
                    className="ml-auto min-h-9 rounded-xl border border-[var(--pc-rust)]/40 px-3 text-xs text-[var(--pc-rust)] hover:bg-[var(--pc-rust-soft)]"
                    onClick={() => setConfirmDisconnect("garmin")}
                  >
                    {t("settings.integrations.disconnect")}
                  </button>
                )}
              </div>
              {remaining !== null || importedCount > 0 ? (
                <p className="text-xs tabular-nums text-[var(--pc-muted)]">
                  {t("settings.integrations.imported_count", {
                    count: importedCount,
                  })}
                  {remaining !== null
                    ? ` · ${t("settings.integrations.remaining")}: ${remaining}`
                    : ""}
                </p>
              ) : null}
            </div>
          ) : (
            <div className="flex flex-wrap gap-2">
              <input
                type="password"
                value={apiKey}
                onChange={(event) => setApiKey(event.target.value)}
                placeholder={t("settings.integrations.api_key")}
                className="min-h-10 flex-1 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3 text-sm"
              />
              <button
                type="button"
                className="btn-primary min-h-10 px-3 text-sm"
                onClick={() => void connectGarminAccount()}
              >
                {t("settings.integrations.connect")}
              </button>
            </div>
          )}
        </article>

        <article className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-[var(--pc-border)] p-3">
          <div>
            <h3 className="text-sm font-semibold">Strava</h3>
            <p className="text-xs text-[var(--pc-muted)]">
              {strava?.connected
                ? t("settings.integrations.connected")
                : strava && !strava.configured
                  ? t("settings.integrations.not_configured")
                  : t("settings.integrations.disconnected")}
            </p>
          </div>
          {strava?.connected ? (
            confirmDisconnect === "strava" ? (
              <div className="flex gap-1.5">
                <button
                  type="button"
                  className="btn-danger min-h-9 px-2.5 text-xs"
                  onClick={() => void disconnectStravaAccount()}
                >
                  {t("settings.confirm_disconnect")}
                </button>
                <button
                  type="button"
                  className="btn-secondary min-h-9 px-2.5 text-xs"
                  onClick={() => setConfirmDisconnect(null)}
                >
                  {t("common.cancel")}
                </button>
              </div>
            ) : (
              <div className="flex gap-2">
                <button
                  type="button"
                  className="btn-secondary min-h-9 px-3 text-xs"
                  onClick={() => {
                    window.location.assign("/api/strava/connect");
                  }}
                >
                  {t("settings.integrations.reconnect")}
                </button>
                <button
                  type="button"
                  className="min-h-9 rounded-xl border border-[var(--pc-rust)]/40 px-3 text-xs text-[var(--pc-rust)] hover:bg-[var(--pc-rust-soft)]"
                  onClick={() => setConfirmDisconnect("strava")}
                >
                  {t("settings.integrations.disconnect")}
                </button>
              </div>
            )
          ) : (
            <button
              type="button"
              className="btn-primary min-h-9 px-3 text-xs"
              disabled={strava !== null && !strava.configured}
              onClick={() => {
                window.location.assign("/api/strava/connect");
              }}
            >
              {t("settings.integrations.connect")}
            </button>
          )}
        </article>
      </div>
    </section>
  );
}
