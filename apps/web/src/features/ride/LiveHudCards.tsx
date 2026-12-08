import { useTranslation } from "react-i18next";

import type {
  BridgeTelemetry,
  RoutePositionView,
} from "../../bridge/bridgeState";
import {
  classifyPowerZone,
  evaluateCadenceFeedback,
  formatClock,
} from "./powerZones";

export interface LiveHudCardsProps {
  telemetry: BridgeTelemetry | null;
  ftpWatts?: number;
  weightKg?: number;
  routePosition?: RoutePositionView | null;
}

export function LiveHudCards({
  telemetry,
  ftpWatts = 250,
  weightKg = 75,
  routePosition = null,
}: LiveHudCardsProps) {
  const { t } = useTranslation();
  const power = telemetry?.watts_3s ?? telemetry?.watts ?? null;
  const targetWatts = telemetry?.target_watts ?? null;
  const ergBias = telemetry?.erg_bias_pct ?? 100;
  const grade = routePosition?.grade_pct ?? telemetry?.grade_pct ?? telemetry?.target_grade_pct ?? null;
  const speed = routePosition?.speed_kph ?? telemetry?.speed_kph ?? null;
  const safeWeight = weightKg > 0 ? weightKg : 75;
  const wPerKg = power !== null ? power / safeWeight : 0;
  const zone = classifyPowerZone(power ?? 0, ftpWatts);
  const cadenceFeedback = evaluateCadenceFeedback(
    telemetry?.cadence_rpm,
    telemetry?.target_cadence_rpm,
  );
  const openEndedRoute = Boolean(
    telemetry?.synthetic_route && (telemetry.total_steps ?? 0) <= 1,
  );

  return (
    <section
      className={openEndedRoute ? "pc-grid-5" : "pc-grid-6"}
      data-testid="live-hud-cards"
      aria-label={t("ride.live_hud")}
    >
      <article
        className="pc-hud-kpi"
        style={{ borderTop: `3px solid ${zone.color}` }}
        data-testid="hud-power-card"
      >
        <div className="flex items-center justify-between gap-2">
          <span className="pc-hud-label">{t("ride.power_3s")}</span>
          <span className="pc-pill text-[11px] font-semibold" data-testid="hud-power-zone">
            {zone.id}
          </span>
        </div>
        <div className="pc-hud-value">
          {power !== null ? `${Math.round(power)} ${t("ride.watts")}` : `-- ${t("ride.watts")}`}
        </div>
        <div className="pc-hud-sub">
          {targetWatts !== null
            ? t("ride.target_with_bias", { watts: Math.round(targetWatts), bias: ergBias })
            : grade !== null
              ? t("ride.grade_inline", { grade: `${grade >= 0 ? "+" : ""}${grade.toFixed(1)}` })
              : "—"}
        </div>
      </article>

      <article className="pc-hud-kpi">
        <span className="pc-hud-label">{t("ride.watts_per_kg")}</span>
        <div className="pc-hud-value">{wPerKg.toFixed(2)}</div>
        <div className="pc-hud-sub">W/kg</div>
      </article>

      <article className="pc-hud-kpi">
        <span className="pc-hud-label">{t("ride.heart_rate")}</span>
        <div className="pc-hud-value">
          {telemetry?.hr_bpm !== null && telemetry?.hr_bpm !== undefined
            ? telemetry.hr_bpm
            : "--"}
        </div>
        <div className="pc-hud-sub">{t("ride.bpm")}</div>
      </article>

      <article className="pc-hud-kpi">
        <div className="flex items-center justify-between gap-1">
          <span className="pc-hud-label">{t("ride.cadence")}</span>
          {cadenceFeedback ? (
            <span
              className={
                cadenceFeedback === "on_target"
                  ? "pc-pill pc-pill-green text-[11px]"
                  : cadenceFeedback === "spin_up"
                    ? "pc-pill pc-pill-amber text-[11px]"
                    : "pc-pill pc-pill-blue text-[11px]"
              }
            >
              {t(`ride.cadence_${cadenceFeedback}`)}
            </span>
          ) : null}
        </div>
        <div className="pc-hud-value">
          {telemetry?.cadence_rpm !== null && telemetry?.cadence_rpm !== undefined
            ? telemetry.cadence_rpm
            : "--"}
        </div>
        <div className="pc-hud-sub">{t("ride.rpm")}</div>
      </article>

      {!openEndedRoute ? (
        <article className="pc-hud-kpi" data-testid="hud-step-countdown">
          <span className="pc-hud-label truncate">
            {telemetry?.step_label?.trim() || t("ride.ready")}
          </span>
          <div className="pc-hud-value">
            {formatClock(telemetry?.step_remaining_s ?? 0)}
          </div>
          <div className="pc-hud-sub">
            {telemetry && telemetry.total_steps > 0
              ? t("ride.step_counter", {
                  current: Math.min(telemetry.total_steps, telemetry.step_index + 1),
                  total: telemetry.total_steps,
                })
              : "—"}
          </div>
        </article>
      ) : null}

      <article className="pc-hud-kpi">
        <span className="pc-hud-label">{t("ride.virtual_speed")}</span>
        <div className="pc-hud-value">
          {speed !== null ? speed.toFixed(1) : "--"}
        </div>
        <div className="pc-hud-sub">
          {grade !== null
            ? `${t("ride.kph")} · ${grade >= 0 ? "+" : ""}${grade.toFixed(1)}%`
            : t("ride.kph")}
        </div>
      </article>
    </section>
  );
}
