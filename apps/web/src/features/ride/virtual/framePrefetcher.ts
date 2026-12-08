import type {
  RouteImageryFrame,
  RouteImageryManifest,
} from "@paincave/contracts";

export type PrefetchedFrameCacheValue = Blob | HTMLImageElement | string;

export type FramePrefetchFetch = (
  input: RequestInfo | URL,
  init?: RequestInit,
) => Promise<Response>;

export interface FramePrefetchOptions {
  lookaheadFrames?: number;
  behindFrames?: number;
  fetchImplementation?: FramePrefetchFetch;
  createObjectUrl?: (blob: Blob) => string;
  revokeObjectUrl?: (url: string) => void;
}

export function clampFrameCount(count: number): number {
  if (!Number.isFinite(count)) return 8;
  return Math.max(5, Math.min(10, Math.round(count)));
}

export function calculateLookaheadFrameCount(speedKph: number): number {
  if (!Number.isFinite(speedKph) || speedKph <= 0) return 8;
  return clampFrameCount(5 + speedKph / 10);
}

export function binarySearchFrameIndex(
  frames: readonly RouteImageryFrame[],
  distanceM: number,
): number {
  if (frames.length === 0) return -1;
  let low = 0;
  let high = frames.length;
  while (low < high) {
    const middle = low + Math.floor((high - low) / 2);
    if ((frames[middle]?.distance_m ?? 0) < distanceM) low = middle + 1;
    else high = middle;
  }
  return low;
}

export const findFrameIndex = binarySearchFrameIndex;
export const findNextFrameIndex = binarySearchFrameIndex;
export const findFrameIndexAtDistance = binarySearchFrameIndex;
export const getFramePrefetchWindow = getPrefetchWindow;
export const prefetchNextFrames = getPrefetchWindow;

export function findCurrentFrameIndex(
  frames: readonly RouteImageryFrame[],
  distanceM: number,
): number {
  if (frames.length === 0) return -1;
  let low = 0;
  let high = frames.length;
  while (low < high) {
    const middle = low + Math.floor((high - low) / 2);
    if ((frames[middle]?.distance_m ?? 0) <= distanceM) low = middle + 1;
    else high = middle;
  }
  return Math.max(0, low - 1);
}

export function getPrefetchWindow(
  frames: readonly RouteImageryFrame[],
  distanceM: number,
  lookaheadFrames = 8,
): readonly RouteImageryFrame[] {
  if (frames.length === 0) return [];
  const start = Math.max(0, binarySearchFrameIndex(frames, distanceM));
  const count = clampFrameCount(lookaheadFrames);
  return frames.slice(start, start + count);
}

export function buildFramePrefetchPlan(
  frames: readonly RouteImageryFrame[],
  distanceM: number,
  speedKph = 0,
  behindFrames = 5,
  lookaheadFrames?: number,
): {
  currentIndex: number;
  lookaheadCount: number;
  frames: readonly RouteImageryFrame[];
  staleBeforeIndex: number;
} {
  const sorted = [...frames].sort(
    (left, right) => left.distance_m - right.distance_m,
  );
  const nearestIndex = findCurrentFrameIndex(sorted, distanceM);
  const lookaheadCount = lookaheadFrames === undefined
    ? calculateLookaheadFrameCount(speedKph)
    : clampFrameCount(lookaheadFrames);
  const currentIndex = binarySearchFrameIndex(sorted, distanceM);
  const windowStart = currentIndex < 0
    ? 0
    : Math.max(0, currentIndex);
  const staleBeforeIndex = Math.max(
    0,
    nearestIndex - Math.max(5, behindFrames),
  );
  return {
    currentIndex,
    lookaheadCount,
    frames: sorted.slice(windowStart, windowStart + lookaheadCount),
    staleBeforeIndex,
  };
}

export class FramePrefetcher {
  readonly cache = new Map<string, PrefetchedFrameCacheValue>();
  private readonly options: Required<
    Pick<FramePrefetchOptions, "lookaheadFrames" | "behindFrames">
  >;
  private readonly fetchImplementation: FramePrefetchFetch | null;
  private readonly createObjectUrl: ((blob: Blob) => string) | null;
  private readonly revokeObjectUrl: ((url: string) => void) | null;
  private readonly pending = new Map<string, Promise<PrefetchedFrameCacheValue | null>>();
  private readonly objectUrls = new Set<string>();
  private readonly activeUrls = new Set<string>();
  private readonly manifest: RouteImageryManifest;

  constructor(
    manifest: RouteImageryManifest,
    options: FramePrefetchOptions = {},
  ) {
    this.manifest = manifest;
    this.options = {
      lookaheadFrames: clampFrameCount(options.lookaheadFrames ?? 8),
      behindFrames: Math.max(0, options.behindFrames ?? 5),
    };
    this.fetchImplementation =
      options.fetchImplementation ??
      (typeof globalThis.fetch === "function" ? globalThis.fetch : null);
    this.createObjectUrl =
      options.createObjectUrl ??
      (typeof URL.createObjectURL === "function"
        ? (blob: Blob) => URL.createObjectURL(blob)
        : null);
    this.revokeObjectUrl =
      options.revokeObjectUrl ??
      (typeof URL.revokeObjectURL === "function"
        ? (url: string) => URL.revokeObjectURL(url)
        : null);
  }

  get size(): number {
    return this.cache.size;
  }

  getCacheSize(): number {
    return this.cache.size;
  }

  get(url: string): PrefetchedFrameCacheValue | undefined {
    return this.cache.get(url);
  }

  has(url: string): boolean {
    return this.cache.has(url);
  }

  async prefetchFrame(
    frame: RouteImageryFrame,
  ): Promise<PrefetchedFrameCacheValue | null> {
    const url = frame.image_url.trim();
    if (!url) return null;
    const cached = this.cache.get(url);
    if (cached !== undefined) return cached;
    const pending = this.pending.get(url);
    if (pending) return pending;

    if (url.startsWith("data:") || url.startsWith("blob:")) {
      this.cache.set(url, url);
      return url;
    }
    if (!this.fetchImplementation) {
      this.cache.set(url, url);
      return url;
    }

    const request = (async () => {
      try {
        const response = await this.fetchImplementation?.(url, {
          method: "GET",
          credentials: "omit",
        });
        if (!response || !response.ok) return null;
        if (this.activeUrls.size > 0 && !this.activeUrls.has(url)) return null;
        const blob = await response.blob();
        if (this.activeUrls.size > 0 && !this.activeUrls.has(url)) return null;
        if (this.createObjectUrl) {
          const objectUrl = this.createObjectUrl(blob);
          this.objectUrls.add(objectUrl);
          this.cache.set(url, objectUrl);
          return objectUrl;
        }
        this.cache.set(url, blob);
        return blob;
      } catch {
        return null;
      } finally {
        this.pending.delete(url);
      }
    })();
    this.pending.set(url, request);
    return request;
  }

  async prefetch(
    distanceM: number,
    speedKph = 0,
  ): Promise<readonly RouteImageryFrame[]> {
    const plan = buildFramePrefetchPlan(
      this.manifest.frames,
      distanceM,
      speedKph,
      this.options.behindFrames,
      this.options.lookaheadFrames,
    );
    this.setActiveWindow(plan.frames);
    await Promise.all(plan.frames.map((frame) => this.prefetchFrame(frame)));
    this.releaseStale(plan.staleBeforeIndex);
    return plan.frames;
  }

  update(
    distanceM: number,
    speedKph = 0,
  ): readonly RouteImageryFrame[] {
    const plan = buildFramePrefetchPlan(
      this.manifest.frames,
      distanceM,
      speedKph,
      this.options.behindFrames,
      this.options.lookaheadFrames,
    );
    this.setActiveWindow(plan.frames);
    this.releaseStale(plan.staleBeforeIndex);
    void this.prefetchWindow(plan.frames).then(() => {
      this.releaseStale(plan.staleBeforeIndex);
    });
    return plan.frames;
  }

  prefetchFrames(
    distanceM: number,
    speedKph = 0,
  ): Promise<readonly RouteImageryFrame[]> {
    return this.prefetch(distanceM, speedKph);
  }

  release(distanceM: number): void {
    const sorted = [...this.manifest.frames].sort(
      (left, right) => left.distance_m - right.distance_m,
    );
    const currentIndex = findCurrentFrameIndex(sorted, distanceM);
    this.releaseStale(
      Math.max(0, currentIndex - this.options.behindFrames),
    );
  }

  clear(): void {
    for (const url of this.objectUrls) {
      this.revokeObjectUrl?.(url);
    }
    this.objectUrls.clear();
    this.activeUrls.clear();
    this.cache.clear();
  }

  private async prefetchWindow(
    frames: readonly RouteImageryFrame[],
  ): Promise<void> {
    await Promise.all(frames.map((frame) => this.prefetchFrame(frame)));
  }

  private setActiveWindow(frames: readonly RouteImageryFrame[]): void {
    this.activeUrls.clear();
    for (const frame of frames) {
      if (frame.image_url.trim()) this.activeUrls.add(frame.image_url);
      if (frame.thumb_url.trim()) this.activeUrls.add(frame.thumb_url);
    }
  }

  private releaseStale(staleBeforeIndex: number): void {
    const sorted = [...this.manifest.frames].sort(
      (left, right) => left.distance_m - right.distance_m,
    );
    for (let index = 0; index < staleBeforeIndex; index += 1) {
      const frame = sorted[index];
      if (!frame) continue;
      const cached = this.cache.get(frame.image_url);
      if (typeof cached === "string" && this.objectUrls.has(cached)) {
        this.revokeObjectUrl?.(cached);
        this.objectUrls.delete(cached);
      }
      this.cache.delete(frame.image_url);
      this.cache.delete(frame.thumb_url);
    }
  }
}

export function releaseStaleFrames(
  cache: Map<string, PrefetchedFrameCacheValue>,
  frames: readonly RouteImageryFrame[],
  distanceM: number,
  behindFrames = 5,
): void {
  const sorted = [...frames].sort(
    (left, right) => left.distance_m - right.distance_m,
  );
  const currentIndex = findCurrentFrameIndex(sorted, distanceM);
  const staleBeforeIndex = Math.max(
    0,
    currentIndex - Math.max(0, behindFrames),
  );
  for (let index = 0; index < staleBeforeIndex; index += 1) {
    const frame = sorted[index];
    if (!frame) continue;
    cache.delete(frame.image_url);
    cache.delete(frame.thumb_url);
  }
}

export function createFramePrefetcher(
  manifest: RouteImageryManifest,
  options: FramePrefetchOptions = {},
): FramePrefetcher {
  return new FramePrefetcher(manifest, options);
}

export async function prefetchFrames(
  manifest: RouteImageryManifest,
  distanceM: number,
  speedKph = 0,
  options: FramePrefetchOptions = {},
): Promise<readonly RouteImageryFrame[]> {
  const prefetcher = new FramePrefetcher(manifest, options);
  return prefetcher.prefetch(distanceM, speedKph);
}
