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
  const [syncing, setSyncing] = useState(false);
  const [statusKey, setStatusKey] = useState<string | null>(null);
  const [errorKey, setErrorKey] = useState<string | null>(null);
  const [remaining, setRemaining] = useState<number | null>(null);
  const retryTimerRef = useRef<number | null>(null);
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

  const runGarminSync = useCallback(async (automatic = false): Promise<void> => {
    clearRetryTimer();
    if (pageCountRef.current >= MAX_GARMIN_PAGES) {
      setSyncing(false);
      setStatusKey("settings.integrations.page_limit");
      return;
    }
    setSyncing(true);
    setErrorKey(null);
    try {
      const result = await (onSyncGarmin ?? syncGarminPage)();
      pageCountRef.current += 1;
      retryCountRef.current = 0;
      setRemaining(result.remaining_activities);
      if (result.rate_limited) {
        throw new Error("429");
      }
      if (result.has_more && pageCountRef.current < MAX_GARMIN_PAGES) {
        setStatusKey("settings.integrations.sync_more");
        retryTimerRef.current = window.setTimeout(() => {
          void runGarminSync(true);
        }, 500);
        return;
      }
      setStatusKey("settings.integrations.sync_complete");
      setSyncing(false);
    } catch (error) {
      if (error instanceof Error && error.message === "429") {
        if (retryCountRef.current >= MAX_GARMIN_RETRIES) {
          setSyncing(false);
          setErrorKey("settings.integrations.rate_limited");
          return;
        }
        const delay = garminRetryDelayMs(error, retryCountRef.current);
        retryCountRef.current += 1;
        setStatusKey("settings.integrations.rate_limited");
        retryTimerRef.current = window.setTimeout(() => {
          void runGarminSync(true);
        }, delay);
        return;
      }
      if (isRateLimitedError(error)) {
        if (retryCountRef.current >= MAX_GARMIN_RETRIES) {
          setSyncing(false);
          setErrorKey("settings.integrations.rate_limited");
          return;
        }
        const delay = garminRetryDelayMs(error, retryCountRef.current);
        retryCountRef.current += 1;
        setStatusKey("settings.integrations.rate_limited");
        retryTimerRef.current = window.setTimeout(() => {
          void runGarminSync(true);
        }, delay);
        return;
      }
      setSyncing(false);
      setErrorKey("settings.integrations.sync_failed");
    }
  }, [onSyncGarmin]);

  const startSync = (): void => {
    pageCountRef.current = 0;
    retryCountRef.current = 0;
    setRemaining(null);
    void runGarminSync(false);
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
      await refreshGarmin();
      setStatusKey("settings.integrations.disconnected");
    } catch {
      setErrorKey("settings.integrations.disconnect_failed");
    }
  };

  const disconnectStravaAccount = async (): Promise<void> => {
    try {
      await (onDisconnectStrava ?? disconnectStrava)();
      await refreshStrava();
      setStatusKey("settings.integrations.disconnected");
    } catch {
      setErrorKey("settings.integrations.disconnect_failed");
    }
  };

  return (
    <section className="rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-4">
      <div className="flex items-center justify-between gap-3">
        <h2 className="text-base font-semibold">{t("settings.integrations.title")}</h2>
        <button type="button" className="min-h-9 rounded-lg border border-[var(--pc-border)] px-3 text-sm" onClick={() => { void refreshGarmin(); void refreshStrava(); }}>
          {t("common.refresh")}
        </button>
      </div>
      {statusKey ? <p className="mt-3 text-sm text-[var(--pc-green)]" role="status">{t(statusKey)}</p> : null}
      {errorKey ? <p className="mt-3 text-sm text-[var(--pc-rust)]" role="alert">{t(errorKey)}</p> : null}
      <div className="mt-4 grid gap-4">
        <article className="grid gap-3 rounded-xl border border-[var(--pc-border)] p-3">
          <div className="flex items-center justify-between">
            <h3 className="font-medium">Garmin</h3>
            <span className="text-xs text-[var(--pc-muted)]">
              {garmin?.connected ? t("settings.integrations.connected") : t("settings.integrations.disconnected")}
            </span>
          </div>
          {garmin?.connected ? (
            <div className="flex flex-wrap gap-2">
              <button type="button" className="primary-button px-3" onClick={startSync} disabled={syncing}>
                {syncing ? t("settings.integrations.syncing") : t("settings.integrations.sync")}
              </button>
              <button type="button" className="min-h-11 rounded-xl border border-[var(--pc-rust)] px-3 text-[var(--pc-rust)]" onClick={() => void disconnectGarminAccount()}>
                {t("settings.integrations.disconnect")}
              </button>
            </div>
          ) : (
            <div className="flex flex-wrap gap-2">
              <input
                type="password"
                value={apiKey}
                onChange={(event) => setApiKey(event.target.value)}
                placeholder={t("settings.integrations.api_key")}
                className="min-h-11 flex-1 rounded-xl border border-[var(--pc-border)] px-3"
              />
              <button type="button" className="primary-button px-3" onClick={() => void connectGarminAccount()}>
                {t("settings.integrations.connect")}
              </button>
            </div>
          )}
          {remaining !== null ? (
            <p className="text-xs text-[var(--pc-muted)]">
              {t("settings.integrations.remaining")}: {remaining}
            </p>
          ) : null}
        </article>
        <article className="flex items-center justify-between gap-3 rounded-xl border border-[var(--pc-border)] p-3">
          <div>
            <h3 className="font-medium">Strava</h3>
            <p className="text-xs text-[var(--pc-muted)]">
              {strava?.connected ? t("settings.integrations.connected") : t("settings.integrations.disconnected")}
            </p>
          </div>
          {strava?.connected ? (
            <button type="button" className="min-h-11 rounded-xl border border-[var(--pc-rust)] px-3 text-[var(--pc-rust)]" onClick={() => void disconnectStravaAccount()}>
              {t("settings.integrations.disconnect")}
            </button>
          ) : (
            <button type="button" className="primary-button px-3" onClick={() => { window.location.assign("/api/strava/connect"); }}>
              {t("settings.integrations.connect")}
            </button>
          )}
        </article>
      </div>
    </section>
  );
}
