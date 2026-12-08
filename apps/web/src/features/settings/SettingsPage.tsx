import { useState } from "react";
import { useTranslation } from "react-i18next";

import { PageHeader } from "../../components/PageHeader";
import { apiClient } from "../../lib/api";
import i18next, { changeAppLanguage, type AppLanguage } from "../../lib/i18n";
import { IntegrationsSection } from "./IntegrationsSection";
import { NotesSection } from "./NotesSection";
import { ProfileSection } from "./ProfileSection";
import { ThresholdsSection } from "./ThresholdsSection";
import { TokensSection } from "./TokensSection";
import { TrainingBlocksSection } from "./TrainingBlocksSection";

export function SettingsPage() {
  const { t } = useTranslation();
  const [copiedMcp, setCopiedMcp] = useState(false);
  const [signingOut, setSigningOut] = useState(false);

  const activeLocale: AppLanguage = i18next.resolvedLanguage?.startsWith("en")
    ? "en"
    : "fr-CA";

  const mcpUrl =
    typeof window !== "undefined"
      ? `${window.location.origin}/mcp`
      : "/mcp";

  const handleLocaleChange = (locale: AppLanguage) => {
    void changeAppLanguage(locale);
  };

  const handleCopyMcp = async () => {
    try {
      await navigator.clipboard.writeText(mcpUrl);
      setCopiedMcp(true);
      window.setTimeout(() => setCopiedMcp(false), 2000);
    } catch {
      setCopiedMcp(false);
    }
  };

  const handleSignOut = async () => {
    setSigningOut(true);
    try {
      await apiClient.logout();
      window.location.reload();
    } catch {
      setSigningOut(false);
    }
  };

  return (
    <main className="destination" data-testid="settings-page">
      <PageHeader
        title={t("pages.settings.title")}
        subtitle={t("pages.settings.subtitle")}
      />

      {/* Preferences (FR/EN), Remote MCP & Account Row */}
      <div className="mb-4 grid gap-4 lg:grid-cols-3">
        <section
          className="pc-card flex flex-col justify-between gap-3"
          data-testid="settings-language-card"
        >
          <div>
            <h2 className="text-base font-semibold text-[var(--pc-text)]">
              {t("settings.language.title")}
            </h2>
            <p className="mt-1 text-xs text-[var(--pc-muted)]">
              {t("settings.language.subtitle")}
            </p>
          </div>
          <div className="pc-segmented self-start" role="group" aria-label={t("settings.language.title")}>
            <button
              type="button"
              className={activeLocale === "fr-CA" ? "active" : ""}
              aria-pressed={activeLocale === "fr-CA"}
              onClick={() => handleLocaleChange("fr-CA")}
              data-testid="settings-locale-fr"
            >
              FR
            </button>
            <button
              type="button"
              className={activeLocale === "en" ? "active" : ""}
              aria-pressed={activeLocale === "en"}
              onClick={() => handleLocaleChange("en")}
              data-testid="settings-locale-en"
            >
              EN
            </button>
          </div>
        </section>

        <section
          className="pc-card flex flex-col justify-between gap-3"
          data-testid="settings-mcp-card"
        >
          <div>
            <h2 className="text-base font-semibold text-[var(--pc-text)]">
              {t("settings.mcp.title")}
            </h2>
            <p className="mt-1 text-xs text-[var(--pc-muted)]">
              {t("settings.mcp.subtitle")}
            </p>
          </div>
          <div className="flex items-center gap-2">
            <code className="flex-1 truncate rounded-lg bg-[var(--pc-inset)] px-2.5 py-2 text-xs text-[var(--pc-text)]">
              {mcpUrl}
            </code>
            <button
              type="button"
              className="btn-secondary min-h-9 shrink-0 px-3 text-xs"
              onClick={() => void handleCopyMcp()}
              data-testid="copy-mcp-url"
            >
              {copiedMcp ? t("settings.mcp.copied") : t("settings.mcp.copy")}
            </button>
          </div>
        </section>

        <section
          className="pc-card flex flex-col justify-between gap-3"
          data-testid="settings-account-card"
        >
          <div>
            <h2 className="text-base font-semibold text-[var(--pc-text)]">
              {t("settings.account.title")}
            </h2>
            <p className="mt-1 text-xs text-[var(--pc-muted)]">
              {t("settings.account.subtitle")}
            </p>
          </div>
          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              className="min-h-9 rounded-xl border border-[var(--pc-rust)]/40 px-3 text-xs font-medium text-[var(--pc-rust)] hover:bg-[var(--pc-rust-soft)]"
              onClick={() => void handleSignOut()}
              disabled={signingOut}
              data-testid="settings-sign-out"
            >
              {t("auth.sign_out")}
            </button>
          </div>
        </section>
      </div>

      {/* Main 2-column Settings Sections */}
      <div className="grid gap-4 lg:grid-cols-2">
        <ProfileSection />
        <ThresholdsSection />
        <IntegrationsSection />
        <TokensSection />
        <TrainingBlocksSection />
        <NotesSection />
      </div>
    </main>
  );
}

export default SettingsPage;
