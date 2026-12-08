import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import type {
  RouteImageryManifest,
  RoutePayload,
} from "@paincave/contracts";

import { MapLibreMap } from "../MapLibreMap";
import { RouteElevationMap } from "../RouteElevationMap";
import {
  VirtualRideHud,
  type VirtualRideHudFallback,
  type VirtualRideHudView,
} from "./VirtualRideHud";
import { loadRouteImageryManifest } from "./loadRouteImageryManifest";
import { VirtualRideStage } from "./VirtualRideStage";

export interface VirtualRideViewProps {
  route: RoutePayload | null;
  imageryManifest?: RouteImageryManifest | null;
  distanceM?: number | null;
  speedKph?: number | null;
  bearingDeg?: number | null;
  gradePct?: number | null;
  height?: number;
}

export function VirtualRideView({
  route,
  imageryManifest,
  distanceM,
  speedKph,
  bearingDeg,
  gradePct,
  height = 360,
}: VirtualRideViewProps) {
  const { t } = useTranslation();
  const [rideView, setRideView] = useState<VirtualRideHudView>("street");
  const [resolvedImageryManifest, setResolvedImageryManifest] =
    useState<RouteImageryManifest | null>(imageryManifest ?? null);
  const [fallbackReason, setFallbackReason] =
    useState<VirtualRideHudFallback>(null);
  const [hoverDistanceM, setHoverDistanceM] = useState<number | null>(null);

  useEffect(() => {
    if (imageryManifest !== undefined) {
      setResolvedImageryManifest(imageryManifest);
      return;
    }
    if (!route) {
      setResolvedImageryManifest(null);
      setFallbackReason(null);
      return;
    }
    let mounted = true;
    void loadRouteImageryManifest(route)
      .then((manifest) => {
        if (mounted) setResolvedImageryManifest(manifest);
      })
      .catch(() => {
        if (mounted) setResolvedImageryManifest(null);
      });
    return () => {
      mounted = false;
    };
  }, [imageryManifest, route]);

  if (!route) return null;

  const visibleFallback: VirtualRideHudFallback =
    rideView === "3d"
      ? fallbackReason === "offline"
        ? "offline"
        : null
      : fallbackReason;

  return (
    <section
      className="grid gap-3"
      data-testid="virtual-ride-view"
    >
      {rideView === "classic" ? (
        <>
          <div className="pc-card flex flex-wrap items-center justify-between gap-2 py-2.5">
            <div className="flex flex-wrap items-center gap-2">
              <strong className="text-sm text-[var(--pc-text)]">{route.name}</strong>
              {route.loop_route ? (
                <span className="pc-pill text-[11px]">{t("routes.loop_badge")}</span>
              ) : null}
            </div>
            <div
              className="pc-segmented"
              role="group"
              aria-label={t("ride.virtual_view")}
            >
              {([
                ["street", "ride.virtual_street"],
                ["3d", "ride.virtual_3d"],
                ["classic", "ride.virtual_classic"],
              ] as const).map(([mode, labelKey]) => (
                <button
                  type="button"
                  key={mode}
                  aria-pressed={rideView === mode}
                  data-testid={`virtual-view-${mode}`}
                  className={
                    rideView === mode ? "pc-segment-btn active" : "pc-segment-btn"
                  }
                  onClick={() => setRideView(mode)}
                >
                  {t(labelKey)}
                </button>
              ))}
            </div>
          </div>
          <div className="grid gap-3 lg:grid-cols-2">
            <MapLibreMap
              route={route}
              currentDistanceM={distanceM}
              hoverDistanceM={hoverDistanceM}
              height={240}
            />
            <RouteElevationMap
              route={route}
              riderDistanceM={distanceM}
              onHoverDistanceChange={setHoverDistanceM}
              height={180}
            />
          </div>
        </>
      ) : (
        <div className="relative overflow-hidden rounded-2xl border border-[var(--pc-border)]">
          <VirtualRideStage
            manifest={resolvedImageryManifest}
            route={route}
            distanceM={distanceM}
            speedKph={speedKph}
            bearingDeg={bearingDeg}
            viewMode={rideView}
            height={height}
            onFallbackChange={(reason) => setFallbackReason(reason)}
          />
          <VirtualRideHud
            route={route}
            distanceM={distanceM}
            speedKph={speedKph}
            gradePct={gradePct}
            viewMode={rideView}
            fallbackReason={visibleFallback}
            onViewModeChange={setRideView}
          />
        </div>
      )}
    </section>
  );
}
