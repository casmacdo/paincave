import { render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import type {
  RouteImageryManifest,
  RoutePayload,
} from "@paincave/contracts";

import { StreetViewPlayer, alignYawToFrame, calculateForwardZoom } from "./StreetViewPlayer";
import {
  needsMapLibreFallback,
  VirtualRideStage,
} from "./VirtualRideStage";

const manifest: RouteImageryManifest = {
  provider: "mapillary",
  coverage_pct: 100,
  frames: [
    {
      distance_m: 0,
      image_id: "frame-0",
      thumb_url: "https://images.example/thumb-0.jpg",
      image_url: "https://images.example/frame-0.jpg",
      compass_deg: 90,
      is_pano: true,
    },
    {
      distance_m: 40,
      image_id: "frame-40",
      thumb_url: "https://images.example/thumb-40.jpg",
      image_url: "https://images.example/frame-40.jpg",
      compass_deg: 90,
      is_pano: true,
    },
  ],
};

const route: RoutePayload = {
  name: "Boucle",
  points: [
    { lat_deg: 45.5, lon_deg: -73.6, elevation_m: 100 },
    { lat_deg: 45.501, lon_deg: -73.599, elevation_m: 110 },
  ],
  loop_route: false,
  sim_mode: true,
  trainer_difficulty_pct: 100,
};

describe("virtual ride stage", () => {
  it("aligns panorama yaw and applies a subtle forward zoom", () => {
    expect(alignYawToFrame(180, 90)).toBe(90);
    expect(calculateForwardZoom(0, 20)).toBeGreaterThanOrEqual(1);
    expect(calculateForwardZoom(1, 20)).toBeGreaterThan(
      calculateForwardZoom(0, 20),
    );
  });

  it("renders street imagery within coverage", () => {
    render(
      <StreetViewPlayer
        manifest={manifest}
        distanceM={20}
        speedKph={20}
        bearingDeg={90}
      />,
    );
    expect(screen.getByTestId("street-view-player")).toHaveAttribute(
      "data-status",
      "ready",
    );
  });

  it("automatically chooses 3D for coverage gaps and offline mode", () => {
    expect(needsMapLibreFallback({
      distanceM: 0,
      manifest,
      offline: true,
    })).toBe("offline");
    expect(needsMapLibreFallback({
      distanceM: 100,
      manifest,
      gapThresholdM: 60,
    })).toBe("coverage_gap");

    render(
      <VirtualRideStage
        manifest={manifest}
        route={route}
        distanceM={100}
        speedKph={20}
        bearingDeg={90}
        height={300}
      />,
    );
    expect(screen.getByTestId("virtual-ride-stage")).toHaveAttribute(
      "data-view",
      "3d",
    );
  });

  it("honors the 3D view mode", () => {
    render(
      <VirtualRideStage
        manifest={manifest}
        route={route}
        distanceM={20}
        viewMode="3d"
        height={300}
      />,
    );
    expect(screen.getByTestId("maplibre-3d-follow")).toHaveAttribute(
      "data-pitch",
      "65",
    );
  });

  it("reports offline before a forced 3D mode", () => {
    const onFallbackChange = vi.fn();
    render(
      <VirtualRideStage
        manifest={manifest}
        route={route}
        distanceM={20}
        viewMode="3d"
        offline
        onFallbackChange={onFallbackChange}
      />,
    );
    expect(screen.getByTestId("virtual-ride-stage")).toHaveAttribute(
      "data-fallback-reason",
      "offline",
    );
    expect(onFallbackChange).toHaveBeenCalledWith("offline");
  });
});
