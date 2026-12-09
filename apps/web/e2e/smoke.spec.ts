import { expect, test, type Page, type Route } from "@playwright/test";

let authenticated = false;

const cyclingSpec = {
  schema_version: 1,
  sport: "cycling",
  name: "Sweet spot",
  description: "Test workout",
  category: "threshold",
  steps: [
    {
      type: "steady",
      duration_s: 300,
      target_watts: 200,
      cadence_rpm: 90,
      label: "Effort",
    },
  ],
};

const workoutRecord = {
  id: "workout-cycling",
  sport: "cycling",
  name: "Sweet spot",
  description: "Test workout",
  category: "threshold",
  spec: cyclingSpec,
  duration_s: 300,
  created_at: "2026-12-08T12:00:00Z",
};

const routeDetail = {
  route: {
    id: "route-1",
    name: "Boucle test",
    source: "gpx",
    is_preset: false,
    distance_m: 50_000,
    total_ascent_m: 500,
    max_grade_pct: 8,
    loop_route: true,
    is_default: true,
    point_count: 101,
  },
  points: Array.from({ length: 101 }, (_, index) => ({
    lat_deg: 45.5 + index * 0.001,
    lon_deg: -73.6 + index * 0.001,
    elevation_m: 100 + index * 0.2,
  })),
};

async function fulfillJson(
  route: Route,
  status: number,
  body: object,
): Promise<void> {
  await route.fulfill({
    status,
    contentType: "application/json",
    body: JSON.stringify(body),
  });
}

async function mockApi(page: Page): Promise<void> {
  await page.route("**/api/**", async (route) => {
    const request = route.request();
    const url = new URL(request.url());
    const path = url.pathname;
    const method = request.method();

    if (path === "/api/auth/me" || path === "/api/auth/status") {
      if (authenticated) {
        await fulfillJson(route, 200, {
          authenticated: true,
          configured: true,
          auth_mode: "local",
          local_preview: true,
          has_owner: true,
          user: {
            id: "local-user",
            name: "Local Preview",
            email: "local@example.test",
          },
        });
      } else {
        await fulfillJson(route, 200, {
          authenticated: false,
          configured: true,
          auth_mode: "local",
          local_preview: true,
          has_owner: true,
        });
      }
      return;
    }
    if (path === "/api/auth/local-preview" && method === "POST") {
      authenticated = true;
      await fulfillJson(route, 200, {
        ok: true,
        authenticated: true,
        user: {
          id: "local-user",
          name: "Local Preview",
          email: "local@example.test",
        },
      });
      return;
    }
    if (path === "/api/version") {
      await fulfillJson(route, 200, {
        build_sha: "e2e",
        app_env: "development",
      });
      return;
    }
    if (path === "/api/fitness/overview") {
      await fulfillJson(route, 200, {
        current_pmc: { ctl: 40, atl: 35, tsb: 5, ramp_rate_7d: 1 },
        daily_pmc: [],
      });
      return;
    }
    if (path === "/api/fitness/biometrics") {
      await fulfillJson(route, 200, {
        summary: {
          hrv_7d_avg: 52,
          resting_hr_7d_avg: 48,
          sleep_hours_7d_avg: 7.5,
        },
        biometrics: [],
      });
      return;
    }
    if (path === "/api/rides") {
      await fulfillJson(route, 200, { rides: [] });
      return;
    }
    if (path === "/api/calendar") {
      await fulfillJson(route, 200, {
        planned_sessions: [
          {
            id: "session-cycling",
            scheduled_date: "2026-12-08",
            workout_id: "workout-cycling",
            workout_name: "Sweet spot",
            workout_sport: "cycling",
            workout_category: "threshold",
            status: "planned",
          },
        ],
      });
      return;
    }
    if (path === "/api/workouts") {
      await fulfillJson(route, 200, {
        workouts: [
          workoutRecord,
          {
            id: "workout-running",
            sport: "running",
            name: "Easy run",
            description: "",
            category: "easy",
            spec: { schema_version: 1, sport: "running", name: "Easy run", steps: [] },
            duration_s: 1800,
          },
          {
            id: "workout-strength",
            sport: "strength",
            name: "Full body",
            description: "",
            category: "full_body",
            spec: { schema_version: 1, sport: "strength", name: "Full body", blocks: [] },
            duration_s: 3600,
          },
        ],
      });
      return;
    }
    if (path === "/api/routes") {
      await fulfillJson(route, 200, { routes: [routeDetail.route] });
      return;
    }
    if (path === "/api/routes/route-1") {
      await fulfillJson(route, 200, routeDetail);
      return;
    }
    if (path === "/api/routes/gpx") {
      await fulfillJson(route, 201, routeDetail);
      return;
    }
    if (path === "/api/athlete/profile") {
      await fulfillJson(route, 200, {
        profile: {
          user_id: "local-user",
          display_name: "Local Rider",
          timezone: "UTC",
          units: "metric",
          primary_sports: ["cycling"],
          features: { indoor_trainer: true },
        },
        latest_thresholds: null,
      });
      return;
    }
    if (path === "/api/athlete/thresholds") {
      await fulfillJson(route, 200, { thresholds: [] });
      return;
    }
    if (path === "/api/athlete/blocks") {
      await fulfillJson(route, 200, { blocks: [] });
      return;
    }
    if (path === "/api/athlete/notes") {
      await fulfillJson(route, 200, { notes: [] });
      return;
    }
    if (path === "/api/auth/tokens") {
      await fulfillJson(route, 200, { tokens: [] });
      return;
    }
    if (path === "/api/garmin/status") {
      await fulfillJson(route, 200, { connected: false });
      return;
    }
    if (path === "/api/garmin/sync") {
      await fulfillJson(route, 200, {
        ok: true,
        has_more: false,
        remaining_activities: 0,
        activities_found: 0,
        activities_imported: 0,
        activities_skipped: 0,
        biometrics_upserted: 0,
        rate_limited: false,
      });
      return;
    }
    if (path === "/api/strava/status") {
      await fulfillJson(route, 200, {
        configured: false,
        connected: false,
      });
      return;
    }
    await fulfillJson(route, 200, {});
  });
}

async function mockBridge(page: Page): Promise<void> {
  await page.addInitScript(() => {
    interface MockCommand {
      type: string;
    }

    class MockWebSocket {
      static readonly CONNECTING = 0;
      static readonly OPEN = 1;
      static readonly CLOSING = 2;
      static readonly CLOSED = 3;
      readonly url: string;
      readyState = MockWebSocket.CONNECTING;
      onopen: ((event: Event) => void) | null = null;
      onclose: ((event: CloseEvent) => void) | null = null;
      onmessage: ((event: MessageEvent<string>) => void) | null = null;
      onerror: ((event: Event) => void) | null = null;

      constructor(url: string) {
        this.url = url;
        window.setTimeout(() => {
          this.readyState = MockWebSocket.OPEN;
          this.onopen?.(new Event("open"));
        }, 0);
      }

      private emit(payload: object): void {
        this.onmessage?.(
          new MessageEvent("message", { data: JSON.stringify(payload) }),
        );
      }

      send(raw: string): void {
        let command: MockCommand;
        try {
          command = JSON.parse(raw) as MockCommand;
        } catch {
          return;
        }
        if (command.type === "start") {
          const running = {
            type: "telemetry",
            ts_ms: Date.now(),
            ride_uuid: "ride-e2e",
            workout_name: "Sweet spot",
            state: "running",
            elapsed_s: 1,
            step_index: 0,
            total_steps: 1,
            step_label: "Effort",
            step_elapsed_s: 1,
            step_remaining_s: 299,
            mode: "erg",
            target_watts: 200,
            target_grade_pct: null,
            erg_bias_pct: 100,
            target_cadence_rpm: 90,
            watts: 200,
            watts_3s: 200,
            cadence_rpm: 90,
            hr_bpm: 120,
            speed_kph: 35,
            synthetic_route: false,
            lat_deg: null,
            lon_deg: null,
            elevation_m: null,
            distance_m: 0,
            grade_pct: null,
            text_cue: null,
            sensors: {
              trainer: "connected",
              hr: "connected",
              transport: "mock",
              hrv: "ready",
              live_stream: "idle",
            },
            pending_uploads: 0,
          };
          this.emit(running);
          window.setTimeout(() => {
            this.emit({ ...running, state: "auto_paused", elapsed_s: 2 });
          }, 200);
        }
        if (command.type === "stop_and_save") {
          window.setTimeout(() => {
            this.emit({
              type: "ride_saved",
              ride_uuid: "ride-e2e",
              upload_status: "uploaded",
              fit_bytes: 1024,
            });
          }, 100);
        }
      }

      close(): void {
        this.readyState = MockWebSocket.CLOSED;
      }
    }

    Object.defineProperty(window, "WebSocket", {
      configurable: true,
      value: MockWebSocket,
    });
  });
}

test.beforeEach(async ({ page }) => {
  authenticated = false;
  await mockApi(page);
  await mockBridge(page);
});

test("login, i18n, and static asset security", async ({ page }) => {
  await page.goto("/");
  await expect(
    page.getByRole("button", { name: "Continuer avec l'aperçu local" }),
  ).toBeVisible();
  await page
    .getByRole("button", { name: "Continuer avec l'aperçu local" })
    .click();
  await expect(page.getByTestId("overview-page")).toBeVisible();
  await expect(page.locator("html")).toHaveAttribute("lang", "fr-CA");

  await page.getByTestId("overview-settings-link").click();
  await expect(page.getByTestId("settings-page")).toBeVisible();
  await page.getByTestId("settings-locale-en").click();
  await expect(page.locator("html")).toHaveAttribute("lang", "en");

  const response = await page.request.get("/");
  expect(response.headers()["content-security-policy"]).toContain(
    "default-src 'self'",
  );
  expect(response.headers()["referrer-policy"]).toBe(
    "strict-origin-when-cross-origin",
  );
});

test("interval editor preserves focus and route trim drags smoothly", async ({ page }) => {
  authenticated = true;
  await page.goto("/workouts");
  await expect(page.getByTestId("workout-card-workout-cycling")).toBeVisible();
  await page
    .getByTestId("workout-card-workout-cycling")
    .getByRole("button", { name: "Modifier" })
    .click();

  const duration = page.getByLabel("Durée (secondes)");
  await duration.focus();
  await duration.fill("");
  await duration.pressSequentially("600");
  await expect(duration).toBeFocused();
  await expect(duration).toHaveValue("600");

  const watts = page.getByRole("spinbutton", { name: "Watts stables" });
  await watts.focus();
  await watts.fill("");
  await watts.pressSequentially("220");
  await expect(watts).toBeFocused();
  await expect(watts).toHaveValue("220");

  await page.goto("/trainer/routes");
  await expect(page.getByTestId("route-card-route-1")).toBeVisible();
  await expect(page.getByTestId("route-preview")).toBeVisible();

  await page.getByTestId("route-edit-button").click();
  const start = page.getByTestId("route-trim-start");
  await expect(start).toBeVisible();
  await start.scrollIntoViewIfNeeded();
  const startBox = await start.boundingBox();
  if (!startBox) throw new Error("route trim start has no box");
  await page.mouse.move(
    startBox.x + 8,
    startBox.y + startBox.height / 2,
  );
  await page.mouse.down();
  await page.mouse.move(
    startBox.x + startBox.width * 0.4,
    startBox.y + startBox.height / 2,
    { steps: 8 },
  );
  await expect(start).not.toHaveValue("0");
  await page.mouse.up();
  await expect(start).not.toHaveValue("0");

  const end = page.getByTestId("route-trim-end");
  await expect(end).toBeVisible();
  await end.scrollIntoViewIfNeeded();
  const endBox = await end.boundingBox();
  if (!endBox) throw new Error("route trim end has no box");
  await page.mouse.move(
    endBox.x + endBox.width * 0.85,
    endBox.y + endBox.height / 2,
  );
  await page.mouse.down();
  await page.mouse.move(
    endBox.x + endBox.width * 0.55,
    endBox.y + endBox.height / 2,
    { steps: 8 },
  );
  await expect(end).not.toHaveValue("100");
  await page.mouse.up();
  await page.getByTestId("route-edit-save").click();
  await expect(page.getByTestId("route-edit-panel")).toHaveCount(0);
});

test("calendar cycling gate and browser back", async ({ page }) => {
  authenticated = true;
  await page.goto("/overview");
  await expect(page.getByTestId("overview-page")).toBeVisible();
  await page.getByTestId("overview-action-calendar").click();
  await expect(page.getByTestId("calendar-page")).toBeVisible();
  await expect(
    page.getByTestId("load-trainer-workout-cycling"),
  ).toBeVisible();
  await expect(
    page.getByTestId("load-trainer-workout-running"),
  ).toHaveCount(0);
  await expect(
    page.getByTestId("load-trainer-workout-strength"),
  ).toHaveCount(0);
  await page.goBack();
  await expect(page.getByTestId("overview-page")).toBeVisible();
});

test("live ride start, auto-pause, finish, and save", async ({ page }) => {
  authenticated = true;
  await page.goto("/trainer/ride");
  await expect(page.getByRole("button", { name: "Démarrer" })).toBeVisible();
  await page.getByRole("button", { name: "Démarrer" }).click();
  await expect(page.getByText("Auto-pause active")).toBeVisible();
  await page.getByRole("button", { name: "Terminer" }).click();
  await expect(page.getByTestId("finish-ride-modal")).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Effacer le RPE" }),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Effacer le ressenti" }),
  ).toBeVisible();
  await page.getByRole("button", { name: "Enregistrer" }).click();
  await expect(page.getByText("Séance enregistrée.")).toBeVisible();
});
