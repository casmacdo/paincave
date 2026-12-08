import { act, renderHook, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { useAutoUpdate } from "../hooks/useAutoUpdate";
import type { FetchImplementation } from "../lib/api";

describe("useAutoUpdate", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("does not poll while an active ride is present", async () => {
    const fetchImpl = vi.fn<FetchImplementation>(async () =>
      new Response('{"build_sha":"new"}', { status: 200 }),
    );
    const reload = vi.fn();
    const { result } = renderHook(() =>
      useAutoUpdate({
        intervalMs: 60_000,
        rideActive: true,
        fetchImpl,
        reload,
      }),
    );

    await act(async () => {
      await result.current.checkNow();
    });

    expect(fetchImpl).not.toHaveBeenCalled();
    expect(reload).not.toHaveBeenCalled();
  });

  it("rechecks idle state after a version fetch", async () => {
    let idle = true;
    const fetchImpl: FetchImplementation = async () => {
      idle = false;
      return new Response('{"build_sha":"new"}', { status: 200 });
    };
    const reload = vi.fn();
    const { result } = renderHook(() =>
      useAutoUpdate({
        intervalMs: 60_000,
        getIsIdle: () => idle,
        initialBuildSha: "old",
        fetchImpl,
        reload,
      }),
    );

    await act(async () => {
      await result.current.checkNow();
    });

    expect(reload).not.toHaveBeenCalled();
  });

  it("reloads only after an idle check and a changed build SHA", async () => {
    const fetchImpl: FetchImplementation = async () =>
      new Response('{"build_sha":"next"}', { status: 200 });
    const reload = vi.fn();
    const { result } = renderHook(() =>
      useAutoUpdate({
        intervalMs: 60_000,
        initialBuildSha: "current",
        fetchImpl,
        reload,
      }),
    );

    await waitFor(() => {
      expect(result.current.updateAvailable).toBe(true);
    });
    expect(reload).toHaveBeenCalledTimes(1);
  });
});
