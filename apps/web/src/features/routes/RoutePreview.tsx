import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import type { RoutePayload } from "@paincave/contracts";

import { MapLibreMap } from "../ride/MapLibreMap";
import { RouteElevationMap } from "../ride/RouteElevationMap";
import type { RoutePoint } from "./routesApi";

export interface RoutePreviewProps {
  name: string;
  points: readonly RoutePoint[];
  onRangeSelect?: (startIndex: number, endIndex: number) => void;
}

export function RoutePreview({
  name,
  points,
  onRangeSelect,
}: RoutePreviewProps) {
  const { t } = useTranslation();
  const [hoverDistanceM, setHoverDistanceM] = useState<number | null>(null);

  const routePayload = useMemo<RoutePayload | null>(() => {
    if (points.length < 2) return null;
    return {
      name: name || t("routes.preview"),
      points: points.map((p) => ({
        lat_deg: p.lat_deg,
        lon_deg: p.lon_deg,
        elevation_m: p.elevation_m,
      })),
      loop_route: false,
      sim_mode: true,
      trainer_difficulty_pct: 100,
    };
  }, [name, points, t]);

  if (!routePayload) {
    return (
      <section className="pc-card">
        <h2 className="text-base font-semibold text-[var(--pc-text)]">
          {name || t("routes.preview")}
        </h2>
        <p className="mt-2 text-sm text-[var(--pc-muted)]">
          {t("routes.preview_unavailable")}
        </p>
      </section>
    );
  }

  return (
    <section className="grid gap-3" data-testid="route-preview">
      <MapLibreMap
        route={routePayload}
        hoverDistanceM={hoverDistanceM}
        height={240}
      />
      <RouteElevationMap
        route={routePayload}
        onHoverDistanceChange={setHoverDistanceM}
        onRangeSelected={onRangeSelect}
      />
    </section>
  );
}

export default RoutePreview;
