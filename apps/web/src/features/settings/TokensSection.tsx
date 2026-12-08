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
  onCreate?: (label: string, scope: "bridge" | "importer" | "mcp") => Promise<{ token: string }>;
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
      setTokens((current) => current.filter((item) => item.token_hash !== token.token_hash));
      setStatusKey("settings.tokens.deleted");
    } catch {
      setErrorKey("settings.tokens.save_failed");
    }
  };

  return (
    <section className="rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-4">
      <div className="flex items-center justify-between gap-3">
        <h2 className="text-base font-semibold">{t("settings.tokens.title")}</h2>
        <button type="button" className="min-h-9 rounded-lg border border-[var(--pc-border)] px-3 text-sm" onClick={() => void refresh()}>
          {t("common.refresh")}
        </button>
      </div>
      {statusKey ? <p className="mt-3 text-sm text-[var(--pc-green)]" role="status">{t(statusKey)}</p> : null}
      {errorKey ? <p className="mt-3 text-sm text-[var(--pc-rust)]" role="alert">{t(errorKey)}</p> : null}
      {rawToken ? (
        <p className="mt-3 break-all rounded-xl border border-[var(--pc-green)] p-3 font-mono text-xs" role="status">
          {t("settings.tokens.raw_token")}: {rawToken}
        </p>
      ) : null}
      <div className="mt-4 grid gap-3 sm:grid-cols-[minmax(0,1fr)_160px_auto]">
        <input value={label} onChange={(event) => setLabel(event.target.value)} placeholder={t("settings.tokens.label")} className="min-h-11 rounded-xl border border-[var(--pc-border)] px-3" />
        <select value={scope} onChange={(event) => setScope(event.target.value as "bridge" | "importer" | "mcp")} className="min-h-11 rounded-xl border border-[var(--pc-border)] px-3">
          <option value="bridge">bridge</option>
          <option value="importer">importer</option>
          <option value="mcp">mcp</option>
        </select>
        <button type="button" className="primary-button px-3" onClick={() => void add()}>{t("settings.tokens.create")}</button>
      </div>
      {loading ? (
        <p className="mt-3 text-sm text-[var(--pc-muted)]">{t("common.loading")}</p>
      ) : (
        <div className="mt-4 grid gap-2">
          {tokens.map((token) => (
            <article key={token.token_hash} className="flex items-center justify-between gap-3 rounded-xl border border-[var(--pc-border)] p-3">
              <p className="text-sm">{token.label} · {token.scope}</p>
              <button type="button" className="min-h-9 rounded-lg border border-[var(--pc-rust)] px-2 text-xs text-[var(--pc-rust)]" onClick={() => void remove(token)}>
                {t("settings.tokens.delete")}
              </button>
            </article>
          ))}
        </div>
      )}
    </section>
  );
}
