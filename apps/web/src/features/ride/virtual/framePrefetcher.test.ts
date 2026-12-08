import { describe, expect, it, vi } from "vitest";

import type { RouteImageryManifest } from "@paincave/contracts";

import {
  FramePrefetcher,
  binarySearchFrameIndex,
  buildFramePrefetchPlan,
  calculateLookaheadFrameCount,
  findCurrentFrameIndex,
} from "./framePrefetcher";

const manifest: RouteImageryManifest = {
  provider: "mapillary",
  coverage_pct: 100,
  frames: Array.from({ length: 20 }, (_, index) => ({
    distance_m: index * 20,
    image_id: `frame-${index}`,
    thumb_url: `https://images.example/thumb-${index}.jpg`,
    image_url: `https://images.example/frame-${index}.jpg`,
    compass_deg: 90,
    is_pano: true,
  })),
};

describe("frame prefetcher", () => {
  it("binary-searches sorted imagery frames", () => {
    expect(binarySearchFrameIndex(manifest.frames, 100)).toBe(5);
    expect(findCurrentFrameIndex(manifest.frames, 95)).toBe(4);
    expect(binarySearchFrameIndex(manifest.frames, 400)).toBe(20);
  });

  it("plans a bounded 5-10 frame window and stale cutoff", () => {
    const plan = buildFramePrefetchPlan(manifest.frames, 100, 20);
    expect(plan.lookaheadCount).toBeGreaterThanOrEqual(5);
    expect(plan.lookaheadCount).toBeLessThanOrEqual(10);
    expect(plan.frames.length).toBeLessThanOrEqual(10);
    expect(plan.staleBeforeIndex).toBeLessThanOrEqual(0);
  });

  it("keeps lookahead capped for slow and fast riders", () => {
    expect(calculateLookaheadFrameCount(0)).toBeGreaterThanOrEqual(5);
    expect(calculateLookaheadFrameCount(100)).toBeLessThanOrEqual(10);
  });

  it("prefetches frame URLs and releases frames farther than five behind", async () => {
    const fetchImplementation = vi.fn(async (input: RequestInfo | URL) => {
      return new Response(new Uint8Array([1]), {
        status: 200,
      });
    });
    const prefetcher = new FramePrefetcher(manifest, {
      lookaheadFrames: 8,
      behindFrames: 5,
      fetchImplementation,
    });
    await prefetcher.prefetch(100, 20);
    expect(fetchImplementation).toHaveBeenCalled();
    expect(prefetcher.size).toBeGreaterThan(0);

    await prefetcher.prefetch(280, 20);
    for (let index = 0; index < 9; index += 1) {
      expect(prefetcher.has(manifest.frames[index]?.image_url ?? "")).toBe(false);
    }
  });
});
