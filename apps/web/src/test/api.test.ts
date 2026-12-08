import { describe, expect, it } from "vitest";

import {
  apiFetch,
  buildPatchRideBody,
  normalizePowerZoneSeconds,
  isRateLimitedError,
  type FetchImplementation,
} from "../lib/api";

describe("typed API client", () => {
  it("normalizes missing power-zone values to zero", () => {
    expect(normalizePowerZoneSeconds({ z1: 10, z7: 5 })).toEqual({
      z1: 10,
      z2: 0,
      z3: 0,
      z4: 0,
      z5: 0,
      z6: 0,
      z7: 5,
    });
  });

  it("serializes explicit ride rpe and feel null values", () => {
    expect(buildPatchRideBody({ rpe: null, feel: null })).toEqual({
      rpe: null,
      feel: null,
    });
  });

  it("marks HTTP 429 responses as rate limited", async () => {
    const fetchImpl: FetchImplementation = async () =>
      new Response('{"retry_after_s":20}', {
        status: 429,
        statusText: "Too Many Requests",
        headers: { "Content-Type": "application/json" },
      });

    await expect(apiFetch("/api/test", {}, fetchImpl)).rejects.toSatisfy(
      (error: unknown) => isRateLimitedError(error),
    );
  });
});
