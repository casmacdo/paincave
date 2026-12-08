import { env, exports } from "cloudflare:workers";
import { describe, expect, it } from "vitest";

async function login(): Promise<string> {
  const response = await exports.default.fetch(
    new Request("http://127.0.0.1:8787/api/auth/local-preview", {
      method: "POST",
    }),
  );
  if (response.status !== 200) {
    await response.text();
  }
  expect(response.status).toBe(200);
  const cookie = response.headers.get("set-cookie")?.split(";")[0];
  expect(cookie).toBeDefined();
  return cookie ?? "";
}

function rideSummary(
  rideUuid: string,
  rideDay: string,
  tss = 100,
): Record<string, unknown> {
  return {
    ride_uuid: rideUuid,
    name: `Ride ${rideUuid}`,
    source: "indoor_bridge",
    workout_id: null,
    planned_session_id: null,
    started_at: `${rideDay}T12:00:00Z`,
    ride_day: rideDay,
    duration_s: 3600,
    elapsed_s: 3600,
    work_kj: 900,
    distance_m: 30000,
    elevation_gain_m: 200,
    elevation_loss_m: 200,
    avg_power: 250,
    np_watts: 260,
    intensity_factor: 1,
    tss,
    variability_index: 1.04,
    avg_hr: 145,
    max_hr: 175,
    efficiency_factor: null,
    pw_hr_decoupling: null,
    hrr_60s: null,
    time_gt_90_hrmax_s: 120,
    avg_cadence: 90,
    compliance_pct: 98,
    power_zones: {
      z1: 300,
      z2: 600,
      z3: 900,
      z4: 600,
      z5: 120,
      z6: 60,
      z7: 20,
    },
    hr_zones: {
      z1: 300,
      z2: 600,
      z3: 900,
      z4: 600,
      z5: 200,
    },
    quality_flags: { erg_bias: "good" },
    ftp_snapshot: 250,
    lthr_snapshot: 170,
    hrmax_snapshot: 190,
    weight_kg_snapshot: 75,
    rpe: null,
    feel: null,
    notes: "",
    upload_strava: false,
    intervals: [],
    peaks: [
      { duration_s: 300, watts: 280, w_per_kg: 3.73 },
      { duration_s: 1200, watts: 260, w_per_kg: 3.47 },
    ],
  };
}

describe("Core REST parity", () => {
  it("supports athlete profile, thresholds, blocks, and notes", async () => {
    const cookie = await login();
    const profile = await exports.default.fetch(
      new Request("http://127.0.0.1:8787/api/athlete/profile", {
        method: "PUT",
        headers: { Cookie: cookie, "Content-Type": "application/json" },
        body: JSON.stringify({
          display_name: "REST Athlete",
          timezone: "America/Toronto",
          units: "metric",
          primary_sports: ["cycling", "running"],
        }),
      }),
    );
    expect(profile.status).toBe(200);

    const threshold = await exports.default.fetch(
      new Request("http://127.0.0.1:8787/api/athlete/thresholds", {
        method: "POST",
        headers: { Cookie: cookie, "Content-Type": "application/json" },
        body: JSON.stringify({
          effective_from: "2026-12-01",
          ftp_watts: 250,
          lthr_bpm: 170,
          hrmax_bpm: 190,
          weight_kg: 75,
        }),
      }),
    );
    expect(threshold.status).toBe(201);
    const thresholdBody = await threshold.json<{ threshold: { ftp_watts: number } }>();
    expect(thresholdBody.threshold.ftp_watts).toBe(250);

    const block = await exports.default.fetch(
      new Request("http://127.0.0.1:8787/api/athlete/blocks", {
        method: "POST",
        headers: { Cookie: cookie, "Content-Type": "application/json" },
        body: JSON.stringify({
          name: "Build",
          phase: "build",
          start_date: "2026-12-01",
          weekly_hours_target: 8,
          constraints: { tue_max_min: 90 },
        }),
      }),
    );
    expect(block.status).toBe(201);

    const note = await exports.default.fetch(
      new Request("http://127.0.0.1:8787/api/athlete/notes", {
        method: "POST",
        headers: { Cookie: cookie, "Content-Type": "application/json" },
        body: JSON.stringify({
          category: "preference",
          sport: "cycling",
          content: "Keep easy days truly easy",
        }),
      }),
    );
    expect(note.status).toBe(201);
  });

  it("creates, updates, schedules, and completes a workout", async () => {
    const cookie = await login();
    const created = await exports.default.fetch(
      new Request("http://127.0.0.1:8787/api/workouts", {
        method: "POST",
        headers: { Cookie: cookie, "Content-Type": "application/json" },
        body: JSON.stringify({
          schema_version: 1,
          name: "REST Threshold",
          description: "Steady work",
          category: "threshold",
          sport: "cycling",
          steps: [
            { type: "steady", duration_s: 600, target_watts: 250 },
          ],
        }),
      }),
    );
    expect(created.status).toBe(201);
    const createdBody = await created.json<{
      workout: { id: string; name: string };
    }>();
    expect(createdBody.workout.name).toBe("REST Threshold");

    const scheduled = await exports.default.fetch(
      new Request("http://127.0.0.1:8787/api/calendar/sessions", {
        method: "POST",
        headers: { Cookie: cookie, "Content-Type": "application/json" },
        body: JSON.stringify({
          scheduled_date: "2026-12-10",
          workout_id: createdBody.workout.id,
          coach_rationale: "Key threshold session",
        }),
      }),
    );
    expect(scheduled.status).toBe(201);
    const scheduledBody = await scheduled.json<{
      session: { id: string; status: string };
    }>();

    const patched = await exports.default.fetch(
      new Request(
        `http://127.0.0.1:8787/api/calendar/sessions/${encodeURIComponent(scheduledBody.session.id)}`,
        {
          method: "PATCH",
          headers: { Cookie: cookie, "Content-Type": "application/json" },
          body: JSON.stringify({ status: "skipped" }),
        },
      ),
    );
    expect(patched.status).toBe(200);
    const patchedBody = await patched.json<{
      session: { status: string; completed_ride_uuid: string | null };
    }>();
    expect(patchedBody.session.status).toBe("skipped");
    expect(patchedBody.session.completed_ride_uuid).toBeNull();
  });

  it("streams multipart FIT rides to R2 and preserves null RPE/Feel", async () => {
    const cookie = await login();
    const form = new FormData();
    form.set("summary", JSON.stringify(rideSummary("rest-ride-1", "2026-12-08")));
    form.set(
      "fit",
      new File([new Uint8Array([1, 2, 3, 4])], "rest-ride-1.fit", {
        type: "application/vnd.ant.fit",
      }),
    );
    const uploaded = await exports.default.fetch(
      new Request("http://127.0.0.1:8787/api/rides", {
        method: "POST",
        headers: { Cookie: cookie },
        body: form,
      }),
    );
    expect(uploaded.status).toBe(201);
    const uploadBody = await uploaded.json<{
      ride_uuid: string;
      idempotent: boolean;
      r2_fit_key: string;
    }>();
    expect(uploadBody).toMatchObject({
      ride_uuid: "rest-ride-1",
      idempotent: false,
      r2_fit_key: "users/local_preview/fits/rest-ride-1.fit",
    });

    const r2Object = await env.RIDES_BUCKET.get(uploadBody.r2_fit_key);
    expect(r2Object).not.toBeNull();
    expect(await r2Object?.text()).toBe("\u0001\u0002\u0003\u0004");

    const replay = await exports.default.fetch(
      new Request("http://127.0.0.1:8787/api/rides", {
        method: "POST",
        headers: { Cookie: cookie },
        body: (() => {
          const replayForm = new FormData();
          replayForm.set("summary", JSON.stringify(rideSummary("rest-ride-1", "2026-12-08")));
          replayForm.set(
            "fit",
            new File([new Uint8Array([9])], "rest-ride-1.fit", {
              type: "application/vnd.ant.fit",
            }),
          );
          return replayForm;
        })(),
      }),
    );
    expect(replay.status).toBe(200);

    const patched = await exports.default.fetch(
      new Request("http://127.0.0.1:8787/api/rides/rest-ride-1", {
        method: "PATCH",
        headers: { Cookie: cookie, "Content-Type": "application/json" },
        body: JSON.stringify({
          name: "Updated Ride",
          rpe: null,
          feel: null,
          notes: "Done",
        }),
      }),
    );
    expect(patched.status).toBe(200);
    const patchedBody = await patched.json<{
      rpe: number | null;
      feel: number | null;
      name: string;
    }>();
    expect(patchedBody).toMatchObject({
      rpe: null,
      feel: null,
      name: "Updated Ride",
    });
  });

  it("computes exact seven-day PMC ramp from eight consecutive rides", async () => {
    const cookie = await login();
    for (let index = 1; index <= 8; index += 1) {
      const day = `2026-11-${String(index).padStart(2, "0")}`;
      const form = new FormData();
      form.set("summary", JSON.stringify(rideSummary(`pmc-${index}`, day, 100)));
      const response = await exports.default.fetch(
        new Request("http://127.0.0.1:8787/api/rides", {
          method: "POST",
          headers: { Cookie: cookie },
          body: form,
        }),
      );
      expect(response.status).toBe(201);
    }
    const overview = await exports.default.fetch(
      new Request("http://127.0.0.1:8787/api/fitness/overview?days=42", {
        headers: { Cookie: cookie },
      }),
    );
    expect(overview.status).toBe(200);
    const body = await overview.json<{
      daily_pmc: Array<{ day: string; ctl: number; ramp_rate_7d: number }>;
    }>();
    const day8 = body.daily_pmc.find((point) => point.day === "2026-11-08");
    const day1 = body.daily_pmc.find((point) => point.day === "2026-11-01");
    expect(day8?.ctl).toBeDefined();
    expect(day1?.ctl).toBeDefined();
    if (!day8 || !day1) throw new Error("PMC fixtures missing");
    const expected = Math.round(
      (day8.ctl - day1.ctl + Number.EPSILON) * 100,
    ) / 100;
    expect(day8.ramp_rate_7d).toBe(expected);
  });

  it("imports GPX routes and trims to a versioned R2 key", async () => {
    const cookie = await login();
    const gpx = `<?xml version="1.0"?>
      <gpx><trk><name>Test Loop</name><trkseg>
      <trkpt lat="45.5017" lon="-73.5673"><ele>30</ele></trkpt>
      <trkpt lat="45.5027" lon="-73.5683"><ele>35</ele></trkpt>
      <trkpt lat="45.5037" lon="-73.5693"><ele>40</ele></trkpt>
      </trkseg></trk></gpx>`;
    const created = await exports.default.fetch(
      new Request("http://127.0.0.1:8787/api/routes/gpx", {
        method: "POST",
        headers: { Cookie: cookie, "Content-Type": "application/json" },
        body: JSON.stringify({ name: "Test Loop", gpx_xml: gpx }),
      }),
    );
    expect(created.status).toBe(201);
    const createdBody = await created.json<{
      route: { id: string; name: string };
    }>();

    const trimmed = await exports.default.fetch(
      new Request(
        `http://127.0.0.1:8787/api/routes/${encodeURIComponent(createdBody.route.id)}`,
        {
          method: "PATCH",
          headers: { Cookie: cookie, "Content-Type": "application/json" },
          body: JSON.stringify({ trim_start_idx: 1, trim_end_idx: 2 }),
        },
      ),
    );
    expect(trimmed.status).toBe(200);
    const trimmedBody = await trimmed.json<{
      route: { id: string };
      points: unknown[];
    }>();
    expect(trimmedBody.points).toHaveLength(2);
  });

  it("stores Polar H10 biometrics and exposes readiness history", async () => {
    const cookie = await login();
    const polar = await exports.default.fetch(
      new Request("http://127.0.0.1:8787/api/fitness/biometrics/polar", {
        method: "POST",
        headers: { Cookie: cookie, "Content-Type": "application/json" },
        body: JSON.stringify({
          day: "2026-12-08",
          hrv_rmssd_ms: 64,
          average_hr_bpm: 48,
          rr_count: 240,
          duration_s: 300,
        }),
      }),
    );
    expect(polar.status).toBe(200);

    const history = await exports.default.fetch(
      new Request("http://127.0.0.1:8787/api/fitness/biometrics?days=30", {
        headers: { Cookie: cookie },
      }),
    );
    expect(history.status).toBe(200);
    const historyBody = await history.json<{
      biometrics: Array<{ source: string; hrv_rmssd_ms: number }>;
    }>();
    expect(historyBody.biometrics[0]?.source).toBe("polar_h10");
  });

  it("supports batch import and PMC rebuild", async () => {
    const cookie = await login();
    const response = await exports.default.fetch(
      new Request("http://127.0.0.1:8787/api/import/batch", {
        method: "POST",
        headers: { Cookie: cookie, "Content-Type": "application/json" },
        body: JSON.stringify({
          activities: [
            {
              external_provider: "garmin_personal",
              external_id: "archive-1",
              sport: "cycling",
              summary: rideSummary("archive-ride-1", "2026-12-07", 80),
              laps: [],
            },
          ],
          biometrics: [],
        }),
      }),
    );
    expect(response.status).toBe(200);
    const body = await response.json<{
      ok: boolean;
      imported: number;
      skipped: number;
    }>();
    expect(body).toMatchObject({ ok: true, imported: 1, skipped: 0 });

    const rebuild = await exports.default.fetch(
      new Request("http://127.0.0.1:8787/api/import/rebuild-pmc", {
        method: "POST",
        headers: { Cookie: cookie },
      }),
    );
    expect(rebuild.status).toBe(200);
  });

  it("flattens workouts into FlattenedStep[] and caches route imagery manifests in R2", async () => {
    const cookie = await login();
    const created = await exports.default.fetch(
      new Request("http://127.0.0.1:8787/api/workouts", {
        method: "POST",
        headers: { Cookie: cookie, "Content-Type": "application/json" },
        body: JSON.stringify({
          schema_version: 1,
          name: "Repeat Flatten",
          category: "threshold",
          sport: "cycling",
          steps: [
            { type: "ramp", duration_s: 300, start_ftp: 0.5, end_ftp: 0.75, label: "Warmup" },
            {
              type: "repeat",
              count: 2,
              steps: [
                { type: "steady", duration_s: 120, target_ftp: 1.0, label: "Work" },
                { type: "steady", duration_s: 60, target_ftp: 0.55, label: "Rest" },
              ],
            },
          ],
        }),
      }),
    );
    expect(created.status).toBe(201);
    const createdBody = await created.json<{ workout: { id: string } }>();

    const flattened = await exports.default.fetch(
      new Request(`http://127.0.0.1:8787/api/workouts/${createdBody.workout.id}/flattened`, {
        headers: { Cookie: cookie },
      }),
    );
    expect(flattened.status).toBe(200);
    const flatBody = await flattened.json<{
      total_duration_s: number;
      steps: Array<{
        step_index: number;
        start_offset_s: number;
        duration_s: number;
        watts_start: number | null;
        watts_end: number | null;
        is_work_interval: boolean;
      }>;
    }>();
    expect(flatBody.total_duration_s).toBe(660);
    expect(flatBody.steps).toHaveLength(5);
    expect(flatBody.steps[0]?.start_offset_s).toBe(0);
    expect(flatBody.steps[1]?.start_offset_s).toBe(300);
    expect(flatBody.steps[1]?.is_work_interval).toBe(true);
    expect(flatBody.steps[4]?.step_index).toBe(4);

    const gpx = `<?xml version="1.0"?><gpx version="1.1"><trk><name>Imagery Route</name><trkseg>
      <trkpt lat="45.5000" lon="-73.6000"><ele>100</ele></trkpt>
      <trkpt lat="45.5020" lon="-73.5980"><ele>115</ele></trkpt>
    </trkseg></trk></gpx>`;
    const imported = await exports.default.fetch(
      new Request("http://127.0.0.1:8787/api/routes/gpx", {
        method: "POST",
        headers: { Cookie: cookie, "Content-Type": "application/json" },
        body: JSON.stringify({ name: "Imagery Route", gpx_xml: gpx }),
      }),
    );
    expect(imported.status).toBe(201);
    const routeBody = await imported.json<{ route: { id: string } }>();
    const routeId = routeBody.route.id;

    const missing = await exports.default.fetch(
      new Request(`http://127.0.0.1:8787/api/routes/${routeId}/imagery`, {
        headers: { Cookie: cookie },
      }),
    );
    expect(missing.status).toBe(404);
    await missing.text();

    const saved = await exports.default.fetch(
      new Request(`http://127.0.0.1:8787/api/routes/${routeId}/imagery`, {
        method: "PUT",
        headers: { Cookie: cookie, "Content-Type": "application/json" },
        body: JSON.stringify({
          provider: "mapillary",
          coverage_pct: 80,
          frames: [
            {
              distance_m: 0,
              image_id: "img-1",
              thumb_url: "https://images.mapillary.com/thumb-1.jpg",
              image_url: "https://images.mapillary.com/img-1.jpg",
              compass_deg: 45,
              is_pano: true,
            },
          ],
        }),
      }),
    );
    expect(saved.status).toBe(200);
    expect(await saved.json()).toMatchObject({ ok: true, coverage_pct: 80, frame_count: 1 });

    const loaded = await exports.default.fetch(
      new Request(`http://127.0.0.1:8787/api/routes/${routeId}/imagery`, {
        headers: { Cookie: cookie },
      }),
    );
    expect(loaded.status).toBe(200);
    expect(await loaded.json()).toMatchObject({ provider: "mapillary", coverage_pct: 80 });
  });
});
