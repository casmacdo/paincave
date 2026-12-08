# Phase 1: Strangler-Fig PWA Migration (`crates/paincave-web` → `apps/web`)

**Goal:** Replace the 16k-LOC Leptos WASM frontend (`1m40s` builds, zero browser tests) with a fast, modular **Vite + React 19 + TypeScript (strict) + Tailwind CSS + TanStack Query + uPlot + MapLibre GL JS + i18next + Playwright** PWA. Zero backend or `trainer-bridge` changes are required during PRs 1.1–1.5.

**Design & UX Reference:** Follow `docs/UI_STYLE_GUIDE.md` for tokens, palette (`#f4f0e8` theme), typography, and compact Apple-trainer layout. Keep every source file ≤ 400 LOC.

---

## PR 1.1 — `apps/web` Scaffold, Auth, i18n (`fr-CA`/`en`), Router, SW & Auto-Update

- **Goal:** Bootable React+Vite PWA with full design tokens, typed API client, authentication, `fr-CA`/`en` i18n, browser Back history, Service Worker, and idle auto-update.
- **Allowed Files:**
  - `package.json` (add `apps/web` workspace), `apps/web/**` (new)
- **Implementation Details:**
  - Vite + React 19 + TS (`strict: true`, `noUncheckedIndexedAccess: true`) + Tailwind CSS v4 + TanStack Query + Vitest + React Testing Library.
  - `src/lib/i18n.ts` + `src/locales/{fr-CA,en}.json`: Quebec French default (`fr-CA`), `<html lang>` synced on load/toggle, Vitest test asserting **zero missing or extra keys** between `fr-CA` and `en`.
  - `src/lib/api.ts`: typed `fetch` wrapper consuming `packages/contracts` (including `goal_event`, `rate_limited` on HTTP 429, `PowerZoneSeconds` defaults, `PATCH /api/rides` explicit `null` for `rpe`/`feel`).
  - `src/lib/dates.ts`: `localTodayIso()` using browser local `Date` (never `UTC` "today") and `sanitizeReturnTo()` rejecting `//`, `/\`, and control chars.
  - `src/components/AuthScreen.tsx`: Google OAuth sign-in + local preview login calling `onAuthenticated()` to refresh session query (no same-document hash reload trap).
  - `src/App.tsx`: `BrowserRouter` / `pushState` hash router keeping `TrainerWorkspace` mounted across `Ride | Routes | Bridge` sub-tabs so WebGL/map state never remounts.
  - `public/sw.js` + `public/_headers` + `public/manifest.webmanifest`: navigation-only `/index.html` offline fallback, `event.waitUntil` wrapping `clients.claim()` & `cache.put()`, `Referrer-Policy: strict-origin-when-cross-origin`.
  - `src/hooks/useAutoUpdate.ts`: polls `/api/version` when idle, re-checks idle state *after* fetch, and blocks reload during active rides OR active Polar HRV measurements.
- **Non-Goals:** Do not modify `crates/paincave-web` or `wrangler.jsonc` yet.
- **Verification:**
  ```bash
  npm --workspace apps/web run typecheck
  npm --workspace apps/web run test
  npm --workspace apps/web run build
  ```

---

## PR 1.2 — Bridge WebSocket Client, Live Ride HUD, Audio/WakeLock & Finish Modal

- **Goal:** Full indoor riding experience talking to `ws://127.0.0.1:8765/ws` (`trainer-bridge`) with smooth 1Hz `uPlot` telemetry and zero DOM/focus/slider glitches.
- **Allowed Files:**
  - `apps/web/src/bridge/**`, `apps/web/src/features/ride/**`, `apps/web/src/components/FinishRideModal.tsx`, `apps/web/src/lib/audioCues.ts`, `apps/web/src/locales/*.json`
- **Implementation Details:**
  - `src/bridge/useBridgeClient.ts`: connects only after authentication; single clean reconnect timer (cleaned up on unmount); throttles `sessionStorage` backup to every 10s + immediate flush on state/workout transitions; pure state-machine unit tests in Vitest.
  - `src/lib/audioCues.ts`: single lazily-cached `AudioContext` reused across all countdown beeps & transition chimes (calls `.resume()` safely).
  - `src/features/ride/RidePage.tsx` (split into `<LiveHudCards />`, `<LiveWorkoutChart />` using `uPlot`, `<RideTransportControls />`, `<WorkoutPickerDrawer />`, `<RoutePickerDrawer />`):
    - Unified Y-axis (`max(planMax, liveMax)`) and stable `<input type="range">` SIM difficulty slider (never torn down at 1Hz).
    - Auto-Pause / text-cue banner always visible in BOTH ERG and SIM modes; `MapLibreMap` + `RouteElevationMap` shown together when a route is loaded.
    - No nested `<button>` inside workout picker cards; Screen Wake Lock released on unmount; `ArrowUp`/`ArrowDown` shortcuts adjust ERG bias in ERG mode and grade in SIM/Slope mode.
  - `src/components/FinishRideModal.tsx`: RPE & Feel default to **unset (`null`)** (never silently saving RPE 7); Retry Upload checks WS send result and has a bounded timeout so the modal can never lock in `Saving`.
- **Non-Goals:** Do not touch `crates/trainer-bridge`.
- **Verification:**
  ```bash
  npm --workspace apps/web run typecheck
  npm --workspace apps/web run test
  npm --workspace apps/web run build
  ```

---

## PR 1.3 — Workouts Library, Localized Quick Templates & Interval Editor

- **Goal:** Complete cycling/running/strength workout management with a rock-solid interval editor that never loses focus on keystrokes.
- **Allowed Files:**
  - `apps/web/src/features/workouts/**`, `apps/web/src/locales/*.json`
- **Implementation Details:**
  - Split cleanly: `WorkoutsPage.tsx`, `WorkoutFilterBar.tsx` (reusable in Calendar/Ride), `IntervalEditor.tsx`, `QuickWorkoutBuilder.tsx`, `quickTemplates.ts` (all names, descriptions, and step labels localized in `fr-CA` & `en`), `workoutTree.ts` (pure immutable tree edits + Vitest unit tests).
  - Controlled inputs keyed by stable step path—typing never unmounts `<input>` nodes.
  - Localized validation errors (`fr-CA` & `en`), ZWO/ERG/MRC import, FIT/ZWO/ERG export, duplicate/archive with optimistic updates.
- **Non-Goals:** No backend changes.
- **Verification:**
  ```bash
  npm --workspace apps/web run typecheck
  npm --workspace apps/web run test
  ```

---

## PR 1.4 — Calendar Week Grid, Drag-and-Drop & Overview Dashboard

- **Goal:** Multi-sport calendar with drag-and-drop scheduling/swapping and the streamlined Overview dashboard.
- **Allowed Files:**
  - `apps/web/src/features/calendar/**`, `apps/web/src/features/overview/**`, `apps/web/src/locales/*.json`
- **Implementation Details:**
  - `CalendarPage.tsx`, `CalendarDock.tsx`, `CalendarDayCell.tsx`:
    - "Load on Trainer" shown ONLY for `sport === "cycling"`.
    - Drag/drop move, copy, and two-step swap (always invalidating/refreshing calendar query on partial swap failure so UI never drifts from D1).
    - Local-timezone "today" highlight; localized category badges (never raw slugs like `"sweet_spot"`).
  - `OverviewPage.tsx`: readiness KPIs, PMC summary, recent activities, and "Coming up" list excluding `completed`/`skipped` sessions; localized `"FC seuil"` / `"LTHR"`.
- **Non-Goals:** No backend changes.
- **Verification:**
  ```bash
  npm --workspace apps/web run typecheck
  npm --workspace apps/web run test
  ```

---

## PR 1.5 — Analytics Charts (`uPlot`), Activity Detail Modal & Measurements (Polar H10)

- **Goal:** High-performance canvas charts (`uPlot`), ride detail inspection/editing, and Polar H10 resting HRV + live ECG/ACC/RR streams.
- **Allowed Files:**
  - `apps/web/src/features/analytics/**`, `apps/web/src/features/measurements/**`, `apps/web/src/components/ActivityDetailModal.tsx`, `apps/web/src/locales/*.json`
- **Implementation Details:**
  - `uPlot` charts: `PmcChart`, `MmpChart` (union of 42d & 90d durations), `HrvChart` (localized source labels), `RideTimeseriesChart` (hides power axis on HR-only/running rides, resets zoom on ride/bucket switch, ignores stale bucket responses via TanStack Query keys).
  - `ActivityDetailModal.tsx`: full imperial/metric formatting honoring `athlete.units`, edit title/notes/RPE/Feel (with explicit Clear → `null`), Strava retry, delete, extract route, FIT download.
  - `MeasurementsPage.tsx`: tracks attempted measurement key `(started_at_utc, rr_count)` so a failed `save_polar_hrv` never triggers a 1Hz POST storm (shows explicit Retry button); sends `day: null` so Worker uses athlete timezone; disables Start Live Streams when no stream is checked.
- **Non-Goals:** No backend changes.
- **Verification:**
  ```bash
  npm --workspace apps/web run typecheck
  npm --workspace apps/web run test
  ```

---

## PR 1.6 — Routes, Settings, Playwright E2E Suite & Cutover (Delete Leptos)

- **Goal:** Finish Routes & Settings, add Playwright E2E smoke tests covering all critical user journeys, switch Cloudflare Worker static assets to `apps/web/dist`, and delete `crates/paincave-web`.
- **Allowed Files:**
  - `apps/web/src/features/routes/**`, `apps/web/src/features/settings/**`, `apps/web/e2e/**`, `apps/web/playwright.config.ts`
  - `crates/paincave-worker/wrangler.jsonc`, `.github/workflows/deploy.yml`, `crates/paincave-cli/src/verify.rs`, `Cargo.toml`
  - Delete `crates/paincave-web/**`
- **Implementation Details:**
  - `RoutesPage.tsx`: GPX upload (case-insensitive `.gpx`), MapLibre GL JS preview with localized fallback if offline/blocked, smooth trim range sliders (never destroyed mid-drag), duplicate, set default, delete.
  - `SettingsPage.tsx`: independent per-section components (`ProfileSection`, `ThresholdsSection`, `TrainingBlocksSection` with `goal_event`, `IntegrationsSection` with Garmin 429 backoff + `has_more` pagination & Strava, `TokensSection`, `NotesSection`) so refreshing one section never overwrites unsaved edits in another.
  - **Playwright E2E (`apps/web/e2e/smoke.spec.ts`)** running against local preview + mocked/test bridge:
    1. Local preview login → Overview loads in `fr-CA`, language toggle switches to `en` and updates `<html lang>`.
    2. Workout Interval Editor: type multiple characters into duration/watts without losing input focus.
    3. Route Trim slider: drag start/end range sliders smoothly without pointer interruption.
    4. Calendar: cycling workout shows "Load on Trainer", running/strength do not; browser Back returns to previous view.
    5. Live Ride (MockTransport): Start → Auto-Pause banner appears → Finish modal opens with RPE/Feel unset → Save succeeds.
    6. Static asset response carries `Content-Security-Policy` and `Referrer-Policy: strict-origin-when-cross-origin`.
  - Update `wrangler.jsonc` `assets.directory` to `../../apps/web/dist`, update `.github/workflows/deploy.yml` and `verify.rs` to build `apps/web` via Vite instead of `trunk`, and remove `crates/paincave-web` from `Cargo.toml`.
- **Acceptance Criteria:**
  - All Playwright E2E tests pass in headless Chromium.
  - `./scripts/verify.sh --strict` passes cleanly with zero Leptos/trunk build time.
- **Verification:**
  ```bash
  npm --workspace apps/web run typecheck
  npm --workspace apps/web run test
  npm --workspace apps/web run test:e2e
  ./scripts/verify.sh --strict
  ```
