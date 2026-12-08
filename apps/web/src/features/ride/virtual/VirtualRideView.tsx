import { useEffect, useState } from "react";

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
  const [rideView, setRideView] =
    useState<VirtualRideHudView>("street");
  const [resolvedImageryManifest, setResolvedImageryManifest] =
    useState<RouteImageryManifest | null>(imageryManifest ?? null);
  const [fallbackReason, setFallbackReason] =
    useState<VirtualRideHudFallback>(null);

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

  return (
    <section
      className="relative rounded-2xl"
      data-testid="virtual-ride-view"
    >
      {rideView === "classic" ? (
        <div className="relative">
          <div className="grid gap-4 md:grid-cols-2">
            <MapLibreMap
              route={route}
              currentDistanceM={distanceM}
              height={220}
            />
            <RouteElevationMap
              route={route}
              riderDistanceM={distanceM}
              height={220}
            />
          </div>
          <VirtualRideHud
            route={route}
            distanceM={distanceM}
            speedKph={speedKph}
            gradePct={gradePct}
            viewMode="classic"
            fallbackReason={null}
            onViewModeChange={setRideView}
          />
        </div>
      ) : (
        <div className="relative overflow-hidden rounded-2xl">
          <VirtualRideStage
            manifest={resolvedImageryManifest}
            route={route}
            distanceM={distanceM}
            speedKph={speedKph}
            bearingDeg={bearingDeg}
            viewMode={rideView}
            height={height}
            onFallbackChange={(reason) =>
              setFallbackReason(reason)
            }
          />
          <VirtualRideHud
            route={route}
            distanceM={distanceM}
            speedKph={speedKph}
            gradePct={gradePct}
            viewMode={rideView}
            fallbackReason={fallbackReason}
            onViewModeChange={setRideView}
          />
        </div>
      )}
    </section>
  );
}
