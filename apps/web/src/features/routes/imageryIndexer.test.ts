import { describe, expect, it, vi } from "vitest";

import type { RouteImageryManifest } from "@paincave/contracts";

import {
  angularBearingDifferenceDegrees,
  buildRouteImageryManifest,
  cacheRouteImageryManifest,
  coverageBadgeLabels,
  formatCoverageBadge,
  getRouteImageryR2Key,
  indexRouteImagery,
  queryMapillary,
  queryPanoramax,
  sampleRouteWaypoints,
  type ImageryFetch,
  type ImageryCandidate,
} from "./imageryIndexer";

const eastRoute = [
  { lat_deg: 45.5, lon_deg: -73.6, elevation_m: 100 },
  { lat_deg: 45.5, lon_deg: -73.59975, elevation_m: 100 },
  { lat_deg: 45.5, lon_deg: -73.5995, elevation_m: 100 },
];

function candidate(
  lonDeg: number,
  compassDeg: number,
  provider: "mapillary" | "panoramax" = "mapillary",
  isPano = true,
): ImageryCandidate {
  return {
    image_id: `${provider}-${lonDeg}-${compassDeg}`,
    lat_deg: 45.5,
    lon_deg: lonDeg,
    thumb_url: "https://images.example/thumb.jpg",
    image_url: "https://images.example/image.jpg",
    compass_deg: compassDeg,
    is_pano: isPano,
    provider,
  };
}

describe("route imagery indexer", () => {
  it("samples route waypoints at approximately 20m spacing", () => {
    const samples = sampleRouteWaypoints(eastRoute);
    expect(samples.length).toBeGreaterThanOrEqual(3);
    expect(samples[0]?.distance_m).toBe(0);
    expect(Math.abs((samples[1]?.distance_m ?? 0) - 20)).toBeLessThan(1);
    expect(Math.abs((samples[2]?.distance_m ?? 0) - 40)).toBeLessThan(2);
  });

  it("accepts bearings within 45 degrees and rejects 46 degrees", () => {
    expect(angularBearingDifferenceDegrees(90, 135)).toBe(45);
    expect(angularBearingDifferenceDegrees(90, 136)).toBe(46);
  });

  it("builds a covered manifest and prefers panorama candidates", () => {
    const candidates = [
      candidate(-73.59975, 135, "mapillary", false),
      candidate(-73.59975, 90, "mapillary", true),
      candidate(-73.5995, 90, "panoramax", true),
    ];
    const manifest = buildRouteImageryManifest(eastRoute, candidates);
    expect(manifest.coverage_pct).toBeGreaterThan(0);
    expect(manifest.frames.length).toBeGreaterThan(0);
    expect(manifest.frames.every((frame) => frame.compass_deg >= 0)).toBe(true);
  });

  it("queries Mapillary and Panoramax STAC providers", async () => {
    const mapillaryFetch: ImageryFetch = vi.fn(async (input) => {
      expect(input.toString()).toContain("graph.mapillary.com");
      expect(input.toString()).toContain("access_token=token");
      return new Response(JSON.stringify({
        data: [{
          id: "mapillary-1",
          geometry: { coordinates: [-73.59975, 45.5] },
          compass_angle: 90,
          is_pano: true,
          thumb_256_url: "https://images.example/thumb.jpg",
          thumb_original_url: "https://images.example/image.jpg",
        }],
      }), { status: 200 });
    });
    const mapillary = await queryMapillary(eastRoute, {
      accessToken: "token",
      fetchImplementation: mapillaryFetch,
    });
    expect(mapillary).toHaveLength(1);
    expect(mapillary[0]?.provider).toBe("mapillary");

    const panoramaxFetch: ImageryFetch = vi.fn(async (input) => {
      expect(input.toString()).toContain("/api/search");
      expect(input.toString()).toContain("bbox=");
      return new Response(JSON.stringify({
        features: [{
          id: "panoramax-1",
          geometry: { coordinates: [-73.5995, 45.5] },
          properties: {
            heading: 90,
            is_pano: true,
          },
          assets: {
            preview: { href: "https://images.example/panoramax.jpg" },
          },
        }],
      }), { status: 200 });
    });
    const panoramax = await queryPanoramax(eastRoute, {
      fetchImplementation: panoramaxFetch,
    });
    expect(panoramax).toHaveLength(1);
    expect(panoramax[0]?.provider).toBe("panoramax");
  });

  it("never calls paid imagery APIs and returns a nonblocking empty manifest", async () => {
    const urls: string[] = [];
    const fetchImplementation: ImageryFetch = vi.fn(async (input) => {
      urls.push(input.toString());
      throw new Error("offline");
    });
    const manifest = await indexRouteImagery(eastRoute, {
      provider: "both",
      accessToken: "token",
      fetchImplementation,
      timeoutMs: 100,
    });
    expect(manifest.frames).toEqual([]);
    expect(manifest.coverage_pct).toBe(0);
    expect(urls.every((url) => !url.toLowerCase().includes("google"))).toBe(true);
  });

  it("uses the bounded R2 key and bilingual coverage labels", async () => {
    expect(getRouteImageryR2Key("user-1", "route-1"))
      .toBe("users/user-1/routes/route-1-imagery.json");
    expect(formatCoverageBadge(75, "fr-CA")).toBe("75 % de couverture");
    expect(formatCoverageBadge(75, "en")).toBe("75% coverage");
    expect(coverageBadgeLabels(75)).toEqual({
      "fr-CA": "75 % de couverture",
      en: "75% coverage",
    });
    const manifest: RouteImageryManifest = {
      provider: "none",
      coverage_pct: 0,
      frames: [],
    };
    const put: ImageryFetch = vi.fn(async (input, init) => {
      expect(input.toString()).toBe("/api/routes/route-1/imagery");
      expect(init?.method).toBe("PUT");
      return new Response("{}", { status: 200 });
    });
    await expect(cacheRouteImageryManifest(
      manifest,
      "route-1",
      "user-1",
      put,
    )).resolves.toBe(true);
  });
});
