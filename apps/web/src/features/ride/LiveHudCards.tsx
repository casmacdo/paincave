import { useTranslation } from "react-i18next";

import type { BridgeTelemetry } from "../../bridge/bridgeState";

export interface LiveHudCardsProps {
  telemetry: BridgeTelemetry | null;
}

function formatDuration(seconds: number): string {
  const safe = Math.max(0, Math.floor(seconds));
  const hours = Math.floor(safe / 3600);
  const minutes = Math.floor((safe % 3600) / 60);
  const secs = safe % 60;
  if (hours > 0) {
    return `${hours}:${String(minutes).padStart(2, "0")}:${String(secs).padStart(2, "0")}`;
  }
  return `${String(minutes).padStart(2, "0")}:${String(secs).padStart(2, "0")}`;
}

export function LiveHudCards({ telemetry }: LiveHudCardsProps) {
  const { t } = useTranslation();
  const power = telemetry?.watts_3s ?? telemetry?.watts;
  const target = telemetry?.target_watts;

  return (
    <section
      className="grid grid-cols-2 gap-3 md:grid-cols-4"
      data-testid="live-hud-cards"
      aria-label={t("ride.live_hud")}
    >
      <article className="rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-4">
        <p className="text-xs uppercase tracking-wide text-[var(--pc-muted)]">
          {t("ride.power")}
        </p>
        <p className="mt-1 text-3xl font-semibold text-[var(--pc-green-dark)]">
          {power !== null && power !== undefined ? power : "--"}
          <span className="ml-1 text-sm font-normal">{t("ride.watts")}</span>
        </p>
        {target !== null && target !== undefined ? (
          <p className="mt-1 text-xs text-[var(--pc-muted)]">
            {t("ride.target")} {target} {t("ride.watts")}
          </p>
        ) : null}
      </article>

      <article className="rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-4">
        <p className="text-xs uppercase tracking-wide text-[var(--pc-muted)]">
          {t("ride.heart_rate")}
        </p>
        <p className="mt-1 text-2xl font-semibold">
          {telemetry?.hr_bpm ?? "--"}
          <span className="ml-1 text-sm font-normal">{t("ride.bpm")}</span>
        </p>
      </article>

      <article className="rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-4">
        <p className="text-xs uppercase tracking-wide text-[var(--pc-muted)]">
          {t("ride.cadence")}
        </p>
        <p className="mt-1 text-2xl font-semibold">
          {telemetry?.cadence_rpm ?? "--"}
          <span className="ml-1 text-sm font-normal">{t("ride.rpm")}</span>
        </p>
      </article>

      <article className="rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-4">
        <p className="text-xs uppercase tracking-wide text-[var(--pc-muted)]">
          {t("ride.elapsed")}
        </p>
        <p className="mt-1 text-2xl font-semibold tabular-nums">
          {formatDuration(telemetry?.elapsed_s ?? 0)}
        </p>
      </article>
    </section>
  );
}
