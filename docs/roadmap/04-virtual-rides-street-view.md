# Phase 3: $0 Virtual Rides (Street-Level Imagery + MapLibre 3D Terrain)

**Goal:** Ride any uploaded GPX route indoors with real-world street-level imagery synchronized to your Wahoo KICKR speed & gradient—at **$0 API cost** (avoiding Google Street View's ~$7/1,000 panorama billing).

**Imagery Strategy ($0/month):**
1. **Mapillary** (Meta, free developer API token + `mapillary-js`, strong global & North American cyclist coverage).
2. **Panoramax** (open-source STAC API, CC-BY-SA, zero lock-in, strong European & growing North American 360° coverage).
3. **Seamless 3D Fallback:** **MapLibre GL JS 3D terrain + extruded buildings** (OpenFreeMap vector tiles + AWS Terrain DEM tiles) with a third-person follow camera whenever street imagery has a gap or the user is offline.

**Prerequisite:** Phase 1 (`apps/web` in TypeScript + React + MapLibre GL JS).

---

## PR 3.1 — `trainer-bridge` Smooth Route Bearing & Interpolated Position Telemetry

- **Goal:** Add route heading (`bearing_deg`) and optional 4Hz interpolated position events from `trainer-bridge` so virtual ride cameras glide smoothly without changing the authoritative 1Hz ERG/recording clock.
- **Allowed Files:**
  - `crates/paincave-core/src/protocol.rs` (add optional `#[serde(default)] bearing_deg: Option<f64>` to `TelemetrySample` / `BridgeEvent::Telemetry`)
  - `crates/trainer-bridge/src/route.rs`, `crates/trainer-bridge/src/engine/workout.rs`, `crates/trainer-bridge/src/lib.rs`
- **Implementation Details:**
  - Compute forward great-circle `bearing_deg` (`0.0..360.0`) in `SyntheticRoute::position_at()` from segment `(p0 -> p1)` with gentle smoothing across sharp GPX corners.
  - Keep the 1Hz workout/ERG/SQLite loop completely untouched; optionally emit lightweight interpolated `RoutePosition` frames (250ms cadence) when a route is active and speed > 0.
  - Re-export `packages/contracts/generated` via `paincave-cli export-contracts`.
- **Non-Goals:** Do not change FIT encoding, ERG guard, or BLE transport.
- **Verification:**
  ```bash
  cargo test -p paincave-core -p paincave-bridge
  cargo clippy -p paincave-core -p paincave-bridge --all-targets -- -D warnings
  ```

---

## PR 3.2 — Route Street-Imagery Indexer & Cached Sequence Manifest

- **Goal:** Resolve street-level imagery along a GPX route **once** (on import or on-demand "Prepare Virtual View") and cache a compact JSON manifest in R2 so live rides make zero search API calls.
- **Allowed Files:**
  - `apps/web/src/features/routes/imageryIndexer.ts` (or `apps/worker/src/services/imageryIndexer.ts`)
  - `apps/web/src/features/routes/imageryIndexer.test.ts`
  - `packages/contracts/` (add `RouteImageryManifest` schema)
- **Implementation Details:**
  - Sample route waypoints every ~20m (capped to keep indexing fast and free-tier friendly).
  - Query **Mapillary Graph API** (and/or **Panoramax STAC `/api/search`**) by bounding box along route chunks; select images within 25m of track whose `compass_angle` aligns within ±45° of route `bearing_deg` (preferring 360° panoramic frames and continuous sequences).
  - Produce a compact `RouteImageryManifest` (`{ provider, coverage_pct, frames: [{ distance_m, image_id, thumb_url, image_url, compass_deg, is_pano }] }`) saved alongside the route in R2 (`users/{user_id}/routes/{route_id}-imagery.json`).
  - Surface `coverage_pct` badge on the route card (`fr-CA` & `en`).
- **Non-Goals:** Never call Google Street View paid APIs; never block GPX import if imagery lookup fails or times out.
- **Verification:**
  ```bash
  npm --workspace apps/web run typecheck
  npm --workspace apps/web run test
  ```

---

## PR 3.3 — Virtual Ride Stage Renderer (Street View + Prefetch + MapLibre 3D Fallback)

- **Goal:** Render smooth, speed-synchronized street-level playback during indoor rides, automatically falling back to a MapLibre 3D follow-camera on imagery gaps or offline sessions.
- **Allowed Files:**
  - `apps/web/src/features/ride/virtual/**` (new: `VirtualRideStage.tsx`, `StreetViewPlayer.tsx`, `MapLibre3DFollow.tsx`, `framePrefetcher.ts`)
  - `apps/web/package.json` (`mapillary-js` or `photo-sphere-viewer` / lightweight WebGL canvas crossfader)
- **Implementation Details:**
  - `framePrefetcher.ts`: given current `distance_m` and `speed_kph`, binary-searches `RouteImageryManifest.frames` and prefetches the next 5–10 frames into browser image/blob cache (releasing frames >5 behind to cap RAM).
  - `StreetViewPlayer.tsx`: displays current frame with subtle forward zoom proportional to distance-between-frames progress + 250ms crossfade on node transition, aligning yaw to `bearing_deg - compass_deg` for 360° frames.
  - `MapLibre3DFollow.tsx`: automatically activates when next frame is >60m away, imagery is unavailable, or user toggles "3D Map" view—pitched 65° follow camera with `bearing = bearing_deg`, 3D terrain DEM, and extruded buildings.
- **Non-Goals:** Do not add heavy 3D avatar physics engines or require WebGPU-only features (must work on standard Linux Chrome GPU/WebGL2).
- **Verification:**
  ```bash
  npm --workspace apps/web run typecheck
  npm --workspace apps/web run test
  npm --workspace apps/web run build
  ```

---

## PR 3.4 — Virtual Ride HUD Integration, Controls & Playwright E2E

- **Goal:** Integrate `VirtualRideStage` cleanly into `RidePage` with translucent HUD overlays, view switcher (`Street View | 3D Map | Classic`), and automated Playwright E2E tests.
- **Allowed Files:**
  - `apps/web/src/features/ride/RidePage.tsx`, `apps/web/src/features/ride/virtual/**`
  - `apps/web/src/locales/{fr-CA,en}.json`
  - `apps/web/e2e/virtual-ride.spec.ts` (new)
- **Implementation Details:**
  - Add localized view toggle (`Vue rue` / `Carte 3D` / `Classique` and `Street View` / `3D Map` / `Classic`), mini elevation profile + grade badge synced to KICKR SIM mode, and graceful offline notice when street tiles are unreachable.
  - Update CSP `img-src` / `connect-src` in `public/_headers` and Worker headers to allow Mapillary/Panoramax/OpenFreeMap tile domains cleanly.
  - Playwright E2E test with a mocked `RouteImageryManifest` + local fixture images verifying: frames advance as mock rider moves, automatic switch to 3D fallback on a coverage gap, and HUD stays responsive at 1Hz.
- **Verification:**
  ```bash
  npm --workspace apps/web run typecheck
  npm --workspace apps/web run test
  npm --workspace apps/web run test:e2e
  ./scripts/verify.sh --strict
  ```
