import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";
import { describe, expect, it } from "vitest";

import {
  parseFitAndComputeSummary,
  parseGpxRoute,
  validateAndFlattenWorkout,
} from "../index";

interface GoldenRideFixture {
  thresholds: Record<string, unknown>;
  workout_spec: Record<string, unknown>;
  planned_steps: unknown;
  expected: Record<string, unknown>;
}

interface GoldenRunningFixture {
  thresholds: Record<string, unknown>;
  expected: Record<string, unknown>;
  samples: unknown[];
}

function fixturePath(name: string): string {
  return fileURLToPath(new URL(`../../../crates/paincave-core/fixtures/${name}`, import.meta.url));
}

function packageFixturePath(name: string): string {
  return fileURLToPath(new URL(`../fixtures/${name}`, import.meta.url));
}

function readJsonFixture<T>(path: string): T {
  return JSON.parse(readFileSync(path, "utf8")) as T;
}

describe("paincave core wasm parity", () => {
  it("keeps the gzipped WASM bundle below 150 KB", () => {
    const wasm = readFileSync(
      packageFixturePath("../pkg/paincave_core_wasm_bg.wasm"),
    );
    expect(gzipSync(wasm).length).toBeLessThanOrEqual(150 * 1024);
  });

  it("parses a GPX route", () => {
    const routeJson = parseGpxRoute(
      "<gpx><trk><name>Mont Royal</name><trkseg>" +
        '<trkpt lat="45.5017" lon="-73.5673"><ele>50</ele></trkpt>' +
        '<trkpt lat="45.5027" lon="-73.5673"><ele>55</ele></trkpt>' +
        "</trkseg></trk></gpx>",
      "fallback.gpx",
    );
    const route = JSON.parse(routeJson) as Record<string, unknown>;

    expect(route.name).toBe("Mont Royal");
    expect(typeof route.distance_m).toBe("number");
    expect(route.distance_m).toBeGreaterThan(0);
  });

  it("flattens the golden cycling workout", () => {
    const fixture = readJsonFixture<GoldenRideFixture>(
      fixturePath("golden-ride.json"),
    );
    const ftpWatts = fixture.thresholds["ftp_watts"];
    if (typeof ftpWatts !== "number") {
      throw new Error("Golden ride FTP threshold is missing");
    }

    const actual = JSON.parse(
      validateAndFlattenWorkout(
        JSON.stringify(fixture.workout_spec),
        ftpWatts,
      ),
    ) as unknown;
    expect(actual).toEqual(fixture.planned_steps);
  });

  it("matches the golden cycling FIT summary", () => {
    const fixture = readJsonFixture<GoldenRideFixture>(
      fixturePath("golden-ride.json"),
    );
    const fit = new Uint8Array(
      readFileSync(packageFixturePath("golden-ride.fit")),
    );
    const actual = JSON.parse(
      parseFitAndComputeSummary(fit, JSON.stringify(fixture.thresholds)),
    ) as Record<string, unknown>;

    expect(actual.duration_s).toBe(fixture.expected.duration_s);
    expect(actual.elapsed_s).toBe(fixture.expected.elapsed_s);
    expect(actual.np_watts).toBe(fixture.expected.np_watts);
  });

  it("matches the golden running FIT summary", () => {
    const fixture = readJsonFixture<GoldenRunningFixture>(
      fixturePath("golden-running.json"),
    );
    const fit = new Uint8Array(
      readFileSync(packageFixturePath("golden-running.fit")),
    );
    const actual = JSON.parse(
      parseFitAndComputeSummary(fit, JSON.stringify(fixture.thresholds)),
    ) as Record<string, unknown>;

    expect(actual.duration_s).toBe(fixture.expected.duration_s);
    expect(actual.elapsed_s).toBe(fixture.expected.elapsed_s);
    expect(actual.distance_m).toBe(fixture.expected.distance_m);
    expect(actual.avg_hr).toBe(fixture.expected.avg_hr);
    expect(actual.avg_cadence_spm).toBe(fixture.expected.avg_cadence_spm);
    expect(actual.tss).toBe(fixture.expected.tss);
  });
});
