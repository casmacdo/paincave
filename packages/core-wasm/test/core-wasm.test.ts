import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";
import { describe, expect, it } from "vitest";

import {
  parseFitAndComputeSummary,
  parseGpxRoute,
  validateAndFlattenWorkout,
} from "../index";
import { encodeSamplesToFit, type FitFixtureSample } from "./encodeFitFixture";

interface GoldenRideFixture {
  thresholds: Record<string, unknown>;
  workout_spec: Record<string, unknown>;
  planned_steps: unknown;
  samples: FitFixtureSample[];
  expected: Record<string, unknown>;
}

interface GoldenRunningFixture {
  thresholds: Record<string, unknown>;
  expected: Record<string, unknown>;
  samples: FitFixtureSample[];
}

function fixturePath(name: string): string {
  return fileURLToPath(
    new URL(`../../../crates/paincave-core/fixtures/${name}`, import.meta.url),
  );
}

function wasmArtifactPath(): string {
  return fileURLToPath(
    new URL("../pkg/paincave_core_wasm_bg.wasm", import.meta.url),
  );
}

function readJsonFixture<T>(path: string): T {
  return JSON.parse(readFileSync(path, "utf8")) as T;
}

describe("paincave core wasm parity", () => {
  it("keeps the gzipped WASM bundle below 150 KB", () => {
    const wasm = readFileSync(wasmArtifactPath());
    expect(gzipSync(wasm).length).toBeLessThanOrEqual(150 * 1024);
  });

  it("parses a GPX route including Quebec French accents and self-closing points", () => {
    const routeJson = parseGpxRoute(
      "<gpx><metadata><name>Ignored</name></metadata>" +
        "<trk><name>Côte Camillien-Houde — Été</name><trkseg>" +
        '<trkpt lat="45.5017" lon="-73.5673"><ele>50</ele></trkpt>' +
        '<trkpt lat="45.5022" lon="-73.5673"/>' +
        '<trkpt lat="45.5027" lon="-73.5673"><ele>55</ele></trkpt>' +
        "</trkseg></trk></gpx>",
      "fallback.gpx",
    );
    const route = JSON.parse(routeJson) as Record<string, unknown>;

    expect(route.name).toBe("Côte Camillien-Houde — Été");
    expect(typeof route.distance_m).toBe("number");
    expect(route.distance_m).toBeGreaterThan(0);
    expect(Array.isArray(route.points) && route.points.length).toBe(3);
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
    const fit = encodeSamplesToFit("cycling", fixture.samples);
    const actual = JSON.parse(
      parseFitAndComputeSummary(fit, JSON.stringify(fixture.thresholds)),
    ) as Record<string, unknown>;

    expect(actual.duration_s).toBe(fixture.expected.duration_s);
    expect(actual.elapsed_s).toBe(fixture.expected.elapsed_s);
    expect(actual.avg_power).toBe(fixture.expected.avg_power);
    expect(actual.np_watts).toBe(fixture.expected.np_watts);
    expect(actual.intensity_factor).toBe(fixture.expected.intensity_factor);
    expect(actual.tss).toBe(fixture.expected.tss);
    expect(actual.avg_hr).toBe(fixture.expected.avg_hr);
  });

  it("matches the golden running FIT summary", () => {
    const fixture = readJsonFixture<GoldenRunningFixture>(
      fixturePath("golden-running.json"),
    );
    const fit = encodeSamplesToFit("running", fixture.samples);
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
