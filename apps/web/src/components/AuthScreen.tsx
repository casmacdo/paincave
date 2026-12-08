import { useState } from "react";
import { useTranslation } from "react-i18next";

import {
  apiClient,
  type AuthState,
} from "../lib/api";
import {
  changeAppLanguage,
  type AppLanguage,
  SUPPORTED_LANGUAGES,
} from "../lib/i18n";
import { sanitizeReturnTo } from "../lib/dates";

export interface AuthScreenProps {
  onAuthenticated: () => void | Promise<void>;
  authState?: AuthState;
  auth?: AuthState;
  state?: AuthState;
}

function getGoogleReturnTo(): string {
  if (typeof window === "undefined") {
    return "/overview";
  }
  const url = new URL(window.location.href);
  const requested = url.searchParams.get("returnTo");
  if (requested !== null) {
    return sanitizeReturnTo(requested);
  }
  const hash = window.location.hash.trim();
  const legacyPrefixes = [
    "#/",
    "#trainer",
    "#overview",
    "#calendar",
    "#workouts",
    "#trends",
    "#measurements",
    "#settings",
  ];
  if (legacyPrefixes.some((prefix) => hash.startsWith(prefix))) {
    const legacyPath = hash.startsWith("#/") ? hash.slice(1) : `/${hash.slice(1)}`;
    return sanitizeReturnTo(legacyPath);
  }
  return "/overview";
}

export function AuthScreen({
  onAuthenticated,
  authState,
  auth,
  state,
}: AuthScreenProps) {
  const { t, i18n } = useTranslation();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const resolvedAuth = authState ?? auth ?? state;
  const configured = resolvedAuth?.configured ?? true;
  const googleEnabled = resolvedAuth?.providers?.google ?? true;
  const localPreview = resolvedAuth?.local_preview ?? false;
  const hasOwner = resolvedAuth?.has_owner ?? true;

  const handleAuthenticated = (): void => {
    void Promise.resolve(onAuthenticated()).catch(() => {
      setError(t("auth.error"));
      setBusy(false);
    });
  };

  const handleGoogle = async (): Promise<void> => {
    setBusy(true);
    setError(null);
    try {
      const response = await apiClient.startGoogleSignIn(getGoogleReturnTo());
      if (typeof window !== "undefined") {
        try {
          window.location.assign(response.url);
        } catch {
          setError(t("auth.error"));
          setBusy(false);
        }
      }
    } catch {
      setError(t("auth.error"));
      setBusy(false);
    }
  };

  const handleLocalPreview = async (): Promise<void> => {
    setBusy(true);
    setError(null);
    try {
      await apiClient.startLocalPreviewLogin();
      setBusy(false);
      handleAuthenticated();
    } catch {
      setError(t("auth.error"));
      setBusy(false);
    }
  };

  const setLanguage = (language: AppLanguage): void => {
    void changeAppLanguage(language);
  };

  return (
    <main className="auth-shell">
      <section className="auth-card" aria-labelledby="auth-title">
        <div className="auth-header">
          <div className="brand">
            <span className="brand-mark" aria-hidden="true" />
            <strong>{t("app.name")}</strong>
          </div>
          <div className="language-toggle" aria-label={t("common.language")}>
            {SUPPORTED_LANGUAGES.map((language) => (
              <button
                type="button"
                className={
                  i18n.resolvedLanguage === language ||
                  i18n.language?.startsWith(language)
                    ? "language-button active"
                    : "language-button"
                }
                aria-pressed={i18n.resolvedLanguage === language}
                onClick={() => setLanguage(language)}
                key={language}
              >
                {language === "fr-CA" ? "FR" : "EN"}
              </button>
            ))}
          </div>
        </div>

        <h1 id="auth-title">
          {hasOwner ? t("auth.sign_in") : t("auth.owner_setup")}
        </h1>
        <p className="auth-subtitle">
          {hasOwner ? t("auth.subtitle_signin") : t("auth.subtitle_owner")}
        </p>

        {error ? (
          <div className="notice notice-error" role="alert">
            {error}
          </div>
        ) : null}

        {localPreview ? (
          <>
            <div className="notice notice-ready" role="status">
              {t("auth.local_preview_hint")}
            </div>
            <button
              type="button"
              className="primary-button auth-button"
              disabled={busy}
              onClick={() => void handleLocalPreview()}
            >
              {busy ? t("auth.please_wait") : t("auth.continue_local")}
            </button>
          </>
        ) : !configured ? (
          <div className="notice notice-warning" role="status">
            {t("auth.not_configured")}
          </div>
        ) : !googleEnabled ? (
          <div className="notice notice-warning" role="status">
            {t("auth.google_unavailable")}
          </div>
        ) : (
          <button
            type="button"
            className="primary-button auth-button"
            disabled={busy}
            onClick={() => void handleGoogle()}
          >
            {busy ? t("auth.redirecting_google") : t("auth.google")}
          </button>
        )}
      </section>
    </main>
  );
}
