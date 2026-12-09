import { expect, test, type Page, type Route } from "@playwright/test";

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

const routeRecord = {
  id: "route-1",
  name: "Boucle test",
  source: "gpx",
  is_preset: false,
  distance_m: 500,
  total_ascent_m: 12,
  max_grade_pct: 8,
  loop_route: true,
  is_default: true,
  point_count: 3,
};

const routePayload = {
  name: "Boucle test",
  points: [
    { lat_deg: 45.5, lon_deg: -73.6, elevation_m: 100 },
    { lat_deg: 45.501, lon_deg: -73.599, elevation_m: 112 },
    { lat_deg: 45.502, lon_deg: -73.598, elevation_m: 106 },
  ],
  loop_route: true,
  sim_mode: true,
  trainer_difficulty_pct: 100,
};

const imageryManifest = {
  provider: "mapillary",
  coverage_pct: 100,
  frames: [
    {
      distance_m: 0,
      image_id: "frame-0",
      thumb_url: "/fixtures/virtual-frame-0.svg",
      image_url: "/fixtures/virtual-frame-0.svg",
      compass_deg: 90,
      is_pano: true,
    },
    {
      distance_m: 40,
      image_id: "frame-40",
      thumb_url: "/fixtures/virtual-frame-40.svg",
      image_url: "/fixtures/virtual-frame-40.svg",
      compass_deg: 90,
      is_pano: true,
    },
    {
      distance_m: 100,
      image_id: "frame-100",
      thumb_url: "/fixtures/virtual-frame-100.svg",
      image_url: "/fixtures/virtual-frame-100.svg",
      compass_deg: 90,
      is_pano: true,
    },
  ],
};

async function mockVirtualRide(page: Page): Promise<void> {
  await page.route("**/api/**", async (route) => {
    const url = new URL(route.request().url());
    const path = url.pathname;
    if (path === "/api/auth/me" || path === "/api/auth/status") {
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
      return;
    }
    if (path === "/api/version") {
      await fulfillJson(route, 200, {
        build_sha: "e2e",
        app_env: "development",
      });
      return;
    }
    if (path === "/api/routes") {
      await fulfillJson(route, 200, { routes: [routeRecord] });
      return;
    }
    if (path === "/api/routes/route-1/imagery") {
      await fulfillJson(route, 200, imageryManifest);
      return;
    }
    await fulfillJson(route, 200, {});
  });

  await page.route(
    "**/fixtures/virtual-frame-*.svg",
    async (route) => {
      const frameName = new URL(route.request().url()).pathname
        .split("/")
        .at(-1) ?? "virtual.svg";
      await route.fulfill({
        status: 200,
        contentType: "image/svg+xml",
        body: `<svg xmlns="http://www.w3.org/2000/svg" width="640" height="360">
          <rect width="640" height="360" fill="#58768a"/>
          <circle cx="320" cy="180" r="36" fill="#d5e7c7"/>
          <text x="320" y="190" text-anchor="middle" fill="#17211a" font-size="28">${frameName}</text>
        </svg>`,
      });
    },
  );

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
      private intervalId: number | null = null;

      constructor(url: string) {
        this.url = url;
        window.setTimeout(() => {
          this.readyState = MockWebSocket.OPEN;
          this.onopen?.(new Event("open"));
          this.emit({
            type: "session_state",
            workout_name: "Boucle test",
            steps: [],
            route: {
              name: "Boucle test",
              points: [
                { lat_deg: 45.5, lon_deg: -73.6, elevation_m: 100 },
                { lat_deg: 45.501, lon_deg: -73.599, elevation_m: 112 },
                { lat_deg: 45.502, lon_deg: -73.598, elevation_m: 106 },
              ],
              loop_route: true,
              sim_mode: true,
              trainer_difficulty_pct: 100,
            },
            history: [],
          });
          let elapsed = 1;
          let distance = 20;
          const emitTelemetry = () => {
            const grade = 5 + (distance / 20) * 0.5;
            this.emit({
              type: "telemetry",
              ts_ms: Date.now(),
              ride_uuid: "ride-virtual-e2e",
              workout_name: "Boucle test",
              state: "running",
              elapsed_s: elapsed,
              step_index: 0,
              total_steps: 1,
              step_label: "Route",
              step_elapsed_s: elapsed,
              step_remaining_s: 360,
              mode: "slope",
              target_watts: null,
              target_grade_pct: grade,
              erg_bias_pct: 100,
              target_cadence_rpm: 90,
              watts: 180,
              watts_3s: 180,
              cadence_rpm: 90,
              hr_bpm: 132,
              speed_kph: 20,
              synthetic_route: true,
              lat_deg: 45.5,
              lon_deg: -73.6,
              elevation_m: 100,
              distance_m: distance,
              grade_pct: grade,
              bearing_deg: 90,
              text_cue: null,
              sensors: {
                trainer: "connected",
                hr: "connected",
                transport: "mock",
                hrv: "ready",
                live_stream: "idle",
              },
              pending_uploads: 0,
            });
            elapsed += 1;
            distance = Math.min(100, distance + 20);
          };
          emitTelemetry();
          this.intervalId = window.setInterval(emitTelemetry, 1000);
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
        if (command.type === "start") return;
      }

      close(): void {
        if (this.intervalId !== null) {
          window.clearInterval(this.intervalId);
          this.intervalId = null;
        }
        this.readyState = MockWebSocket.CLOSED;
      }
    }

    let simulatedOnline = true;
    Object.defineProperty(navigator, "onLine", {
      configurable: true,
      get: () => simulatedOnline,
    });
    window.addEventListener("offline", () => {
      simulatedOnline = false;
    });
    window.addEventListener("online", () => {
      simulatedOnline = true;
    });

    Object.defineProperty(window, "WebSocket", {
      configurable: true,
      value: MockWebSocket,
    });
  });
}

test("virtual ride advances frames and falls back with a responsive HUD", async ({
  context,
  page,
}) => {
  await mockVirtualRide(page);
  await page.goto("/trainer/ride");

  await expect(page.getByTestId("ride-page")).toBeVisible();
  await expect(page.getByTestId("virtual-ride-hud")).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Vue rue" }),
  ).toHaveAttribute("aria-pressed", "true");
  await expect(
    page.getByRole("button", { name: "Carte 3D" }),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Classique" }),
  ).toBeVisible();
  await expect(page.getByTestId("virtual-elevation-profile")).toBeVisible();

  const stage = page.getByTestId("virtual-ride-stage");
  await expect(stage).toBeVisible();
  await expect(stage).toHaveAttribute("data-view", "street", {
    timeout: 5000,
  });
  await expect(page.getByTestId("street-view-current"))
    .toHaveAttribute("src", /frame-0\.svg/, { timeout: 5000 });

  await expect
    .poll(async () => {
      const src = await page.getByTestId("street-view-current")
        .getAttribute("src");
      return src?.includes("frame-40.svg") === true;
    }, { timeout: 5000 })
    .toBe(true);

  await expect(page.getByTestId("virtual-ride-hud"))
    .toHaveAttribute("data-distance-m", "100.00", { timeout: 5000 });
  await expect(stage).toHaveAttribute("data-view", "3d", {
    timeout: 5000,
  });
  await expect(page.getByTestId("virtual-fallback-notice")).toBeVisible();

  await page.goto("/settings");
  await expect(page.getByTestId("settings-page")).toBeVisible();
  await page.getByTestId("settings-locale-en").click();
  await page.goto("/trainer/ride");
  await expect(
    page.getByRole("button", { name: "Street View" }),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: "3D Map" }),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Classic" }),
  ).toBeVisible();

  await page.getByRole("button", { name: "Classic" }).click();
  await expect(page.getByTestId("maplibre-map")).toBeVisible();
  await expect(page.getByTestId("route-elevation-map")).toBeVisible();

  await page.getByRole("button", { name: "3D Map" }).click();
  await expect(page.getByTestId("virtual-ride-stage"))
    .toHaveAttribute("data-view", "3d");

  await context.setOffline(true);
  await page.evaluate(() => {
    window.dispatchEvent(new Event("offline"));
  });
  await expect(page.getByTestId("virtual-offline-notice")).toBeVisible({
    timeout: 5000,
  });

  const response = await page.request.get("/");
  expect(response.headers()["content-security-policy"]).toContain(
    "https://*.mapillary.com",
  );
  expect(response.headers()["content-security-policy"]).toContain(
    "https://*.panoramax.xyz",
  );
  expect(response.headers()["content-security-policy"]).toContain(
    "https://*.openfreemap.org",
  );
});
