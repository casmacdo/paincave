import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import {
  createToken,
  deleteToken,
  listTokens,
  type DeviceToken,
} from "./settingsApi";

export interface TokensSectionProps {
  initialTokens?: DeviceToken[];
  onLoad?: () => Promise<DeviceToken[]>;
  onCreate?: (
    label: string,
    scope: "bridge" | "importer" | "mcp",
  ) => Promise<{ token: string }>;
  onDelete?: (tokenHash: string) => Promise<void>;
}

export function TokensSection({
  initialTokens,
  onLoad,
  onCreate,
  onDelete,
}: TokensSectionProps) {
  const { t } = useTranslation();
  const [tokens, setTokens] = useState<DeviceToken[]>(
    initialTokens ? [...initialTokens] : [],
  );
  const [label, setLabel] = useState("");
  const [scope, setScope] = useState<"bridge" | "importer" | "mcp">("bridge");
  const [rawToken, setRawToken] = useState<string | null>(null);
  const [copiedToken, setCopiedToken] = useState(false);
  const [confirmRevokeHash, setConfirmRevokeHash] = useState<string | null>(
    null,
  );
  const [loading, setLoading] = useState(initialTokens === undefined);
  const [statusKey, setStatusKey] = useState<string | null>(null);
  const [errorKey, setErrorKey] = useState<string | null>(null);

  const refresh = async (): Promise<void> => {
    setLoading(true);
    setErrorKey(null);
    try {
      setTokens(await (onLoad ?? listTokens)());
    } catch {
      setErrorKey("settings.tokens.load_failed");
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (initialTokens !== undefined) return;
    void refresh();
  }, [initialTokens, onLoad]);

  const add = async (): Promise<void> => {
    setErrorKey(null);
    try {
      const created = await (onCreate ?? createToken)(label, scope);
      setRawToken(created.token);
      setCopiedToken(false);
      setLabel("");
      await refresh();
      setStatusKey("settings.tokens.created");
    } catch {
      setErrorKey("settings.tokens.save_failed");
    }
  };

  const remove = async (token: DeviceToken): Promise<void> => {
    try {
      await (onDelete ?? deleteToken)(token.token_hash);
      setConfirmRevokeHash(null);
      setTokens((current) =>
        current.filter((item) => item.token_hash !== token.token_hash),
      );
      setStatusKey("settings.tokens.deleted");
    } catch {
      setErrorKey("settings.tokens.save_failed");
    }
  };

  const copyRawToken = async () => {
    if (!rawToken) return;
    try {
      await navigator.clipboard.writeText(rawToken);
      setCopiedToken(true);
    } catch {
      setCopiedToken(false);
    }
  };

  return (
    <section className="pc-card">
      <div className="flex items-center justify-between gap-3">
        <h2 className="text-base font-semibold text-[var(--pc-text)]">
          {t("settings.tokens.title")}
        </h2>
        <button
          type="button"
          className="btn-secondary min-h-8 px-3 text-xs"
          onClick={() => void refresh()}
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
      {rawToken ? (
        <div
          className="mt-3 flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[var(--pc-accent)] bg-[var(--pc-accent-soft)] p-3"
          role="status"
        >
          <p className="break-all font-mono text-xs text-[var(--pc-text)]">
            {t("settings.tokens.raw_token")}: {rawToken}
          </p>
          <button
            type="button"
            className="btn-secondary min-h-8 shrink-0 px-2.5 text-xs"
            onClick={() => void copyRawToken()}
          >
            {copiedToken ? t("settings.mcp.copied") : t("settings.mcp.copy")}
          </button>
        </div>
      ) : null}
      <div className="mt-4 grid gap-2 sm:grid-cols-[minmax(0,1fr)_140px_auto]">
        <input
          value={label}
          onChange={(event) => setLabel(event.target.value)}
          placeholder={t("settings.tokens.label")}
          className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3 text-sm"
        />
        <select
          value={scope}
          onChange={(event) =>
            setScope(event.target.value as "bridge" | "importer" | "mcp")
          }
          className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3 text-sm"
        >
          <option value="bridge">{t("settings.tokens.scopes.bridge")}</option>
          <option value="importer">
            {t("settings.tokens.scopes.importer")}
          </option>
          <option value="mcp">{t("settings.tokens.scopes.mcp")}</option>
        </select>
        <button
          type="button"
          className="btn-primary min-h-10 px-3 text-sm"
          onClick={() => void add()}
        >
          {t("settings.tokens.create")}
        </button>
      </div>
      {loading ? (
        <p className="mt-3 text-sm text-[var(--pc-muted)]">
          {t("common.loading")}
        </p>
      ) : (
        <div className="mt-4 grid gap-2">
          {tokens.map((token) => (
            <article
              key={token.token_hash}
              className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[var(--pc-border)] p-3"
            >
              <div>
                <p className="text-sm font-medium text-[var(--pc-text)]">
                  {token.label}
                </p>
                <p className="text-xs text-[var(--pc-muted)]">
                  {t(`settings.tokens.scopes.${token.scope}`, {
                    defaultValue: token.scope,
                  })}
                  {token.created_at ? ` · ${token.created_at.slice(0, 10)}` : ""}
                </p>
              </div>
              {confirmRevokeHash === token.token_hash ? (
                <div className="flex gap-1.5">
                  <button
                    type="button"
                    className="btn-danger min-h-8 px-2 text-xs"
                    onClick={() => void remove(token)}
                  >
                    {t("settings.confirm_delete")}
                  </button>
                  <button
                    type="button"
                    className="btn-secondary min-h-8 px-2 text-xs"
                    onClick={() => setConfirmRevokeHash(null)}
                  >
                    {t("common.cancel")}
                  </button>
                </div>
              ) : (
                <button
                  type="button"
                  className="min-h-8 rounded-lg border border-[var(--pc-rust)]/40 px-2 text-xs text-[var(--pc-rust)] hover:bg-[var(--pc-rust-soft)]"
                  onClick={() => setConfirmRevokeHash(token.token_hash)}
                >
                  {t("settings.tokens.delete")}
                </button>
              )}
            </article>
          ))}
        </div>
      )}
    </section>
  );
}
