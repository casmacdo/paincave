# Phase 2: Worker Migration to TypeScript + Hono + Per-User Durable Object SQLite (`crates/paincave-worker` → `apps/worker`)

**Goal:** Eliminate `workers-rs` FFI bugs, ~7,000 LOC of hand-rolled auth/OAuth/MCP/multipart code, and 4 MB WASM bloat by moving the cloud Worker to **TypeScript + Hono + Better Auth + `@modelcontextprotocol/sdk` + Per-User SQLite Durable Objects (`UserVaultDO`)**, tested inside real `workerd` (`@cloudflare/vitest-pool-workers`) — 100% within the **$0 Cloudflare Workers Free Plan**.

**Free Tier Budget (Verified):**
- Workers Free: 100,000 req/day, 10ms CPU/fetch, 50 subrequests/fetch.
- Durable Objects SQLite Free: 100,000 req/day, 13,000 GB-s/day, 5,000,000 SQLite row reads/day, 100,000 SQLite row writes/day, 5 GB total storage.
- R2 Free: 10 GB storage, zero egress.

**Multi-Tenant Architecture:**
- **Global Directory D1 (`DIRECTORY_DB`, tiny):** Only holds global routing/auth tables: `user` (id, email, name), `session`, `account`, `verification`, `user_device_tokens` (token_hash → user_id + scope), and `mcp_oauth_*` (clients, codes, tokens).
- **Per-User `UserVaultDO` (SQLite-backed Durable Object, keyed by `env.USER_VAULT.idFromName(userId)`):** Owns ALL personal training data (`athlete_profile`, `athlete_thresholds`, `training_blocks`, `coaching_notes`, `workouts`, `planned_sessions`, `rides`, `ride_intervals`, `ride_peaks`, `activity_laps`, `daily_pmc`, `daily_biometrics`, `routes`, `provider_connections`). **Zero `user_id` columns needed inside `UserVaultDO`—cross-tenant SQL leaks become structurally impossible.**

---

## PR 2.1 — `apps/worker` Scaffold, Security Headers, Better Auth & Real `workerd` Tests

- **Goal:** Bootable Hono Worker with `wrangler types`, mutable static-asset security headers, Better Auth (Google OAuth + local preview + allowlist + atomic single-owner lock), device tokens, and CSRF checks tested in real `workerd`.
- **Allowed Files:**
  - `package.json` (add `apps/worker` workspace), `apps/worker/**` (new)
- **Implementation Details:**
  - `apps/worker/wrangler.jsonc` with `compatibility_flags: ["nodejs_compat"]`, `observability.enabled = true`, `durable_objects.bindings` for `USER_VAULT`, `migrations` with `new_sqlite_classes: ["UserVaultDO"]`, `d1_databases` (`DIRECTORY_DB`), `r2_buckets` (`RIDES_BUCKET`), and `assets` pointing to `../web/dist`.
  - Generate `worker-configuration.d.ts` via `wrangler types` and export `satisfies ExportedHandler<Env>`.
  - Security headers middleware: clones `env.ASSETS.fetch(req)` headers into mutable `new Headers(resp.headers)`, applies `CSP`, `HSTS`, `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, and `Referrer-Policy: strict-origin-when-cross-origin`.
  - Auth via **Better Auth** (D1 adapter) + thin allowlist/single-owner hook + SHA-256 hashed `user_device_tokens` + `Origin`/`Sec-Fetch-Site` CSRF guard on cookie-authenticated mutations + fail-closed `503` when secrets are unset.
  - `@cloudflare/vitest-pool-workers` tests verifying: body-less `DELETE`/`POST` return `200`/`204` (not `400`), static assets carry CSP & `Referrer-Policy`, fail-closed auth, allowlist revocation, and CSRF blocking.
- **Non-Goals:** Do not modify `crates/paincave-worker` yet.
- **Verification:**
  ```bash
  npm --workspace apps/worker run typecheck
  npm --workspace apps/worker run test
  ```

---

## PR 2.2 — `UserVaultDO` (Per-User SQLite Schema, RPC & Strict Isolation)

- **Goal:** Implement `UserVaultDO extends DurableObject<Env>` with embedded Drizzle/SQLite migrations, AES-GCM v2 AAD-bound provider secret storage, typed RPC methods, and full export/`deleteAll()`.
- **Allowed Files:**
  - `apps/worker/src/do/userVault.ts`, `apps/worker/src/do/schema.ts`, `apps/worker/src/do/migrations.ts`, `apps/worker/src/do/crypto.ts`, `apps/worker/test/userVault.test.ts`
- **Implementation Details:**
  - All personal tables live inside `this.ctx.storage.sql` (no `user_id` column required).
  - Run idempotent schema migrations in `this.ctx.blockConcurrencyWhile(...)` on DO wake.
  - Expose clean typed RPC methods grouped by domain (profile/thresholds/blocks/notes, workouts/calendar, rides/PMC/biometrics, routes, provider credentials, `exportAll()`, `deleteAll()`).
  - Enforce `CHECK` constraints matching `packages/contracts` (e.g. `w_prime_j BETWEEN 2000 AND 60000`).
  - `workerd` test proving two users (`userA`, `userB`) get physically separate SQLite instances where writes in `userA` are completely invisible to `userB`.
- **Non-Goals:** No HTTP routes yet.
- **Verification:**
  ```bash
  npm --workspace apps/worker run typecheck
  npm --workspace apps/worker run test
  ```

---

## PR 2.3 — Core REST API Parity on Hono

- **Goal:** Implement all REST routes on Hono delegating to `UserVaultDO` RPC and `RIDES_BUCKET` (`users/{userId}/...`), validated against `packages/contracts` schemas.
- **Allowed Files:**
  - `apps/worker/src/routes/{athlete,workouts,calendar,rides,fitness,routes,import}.ts`
  - `apps/worker/src/services/{pmc,errors}.ts`
  - `apps/worker/test/rest_*.test.ts`
- **Implementation Details:**
  - Exact HTTP path & JSON DTO parity with `apps/web` and `trainer-bridge`:
    - `POST /api/rides`: native Web `request.formData()` (no hand-rolled multipart parser!), streams `.fit` to R2 under `users/{userId}/fits/{ride_uuid}.fit`, idempotent on `ride_uuid`, recomputes PMC incrementally with exact 7-day `ramp_rate_7d` window.
    - `PATCH /api/rides/:uuid`: distinguishes omitted vs explicit `null` for `rpe`/`feel`.
    - `PATCH /api/routes/:id`: versioned R2 key on trim with rollback on failure.
    - `PATCH /api/calendar/sessions/:id`: clears `completed_ride_uuid` when status leaves `'completed'`, preserves two-step drag/drop swaps.
    - `POST /api/fitness/biometrics/polar`: preserves `polar_h10` HRV/RHR against automated Garmin overwrites.
  - Typed `AppError` handler sanitizing all `500` responses (preserving `Set-Cookie` headers) and logging structured JSON with `request_id`.
- **Non-Goals:** Garmin/Strava external sync (PR 2.4) and MCP (PR 2.5).
- **Verification:**
  ```bash
  npm --workspace apps/worker run typecheck
  npm --workspace apps/worker run test
  ```

---

## PR 2.4 — Garmin & Strava Integrations via `UserVaultDO` Alarms

- **Goal:** Move Garmin sync and Strava outbound `.fit` uploads onto `UserVaultDO` Alarms so heavy backfills run **1 activity per alarm tick**, never hitting Cloudflare Workers Free Tier 10ms CPU or 50-subrequest limits.
- **Allowed Files:**
  - `apps/worker/src/routes/{garmin,strava}.ts`
  - `apps/worker/src/services/{garminClient,garminSync,stravaClient}.ts`
  - `apps/worker/src/do/userVault.ts` (`alarm()` handler)
  - `apps/worker/test/{garmin,strava}.test.ts`
- **Implementation Details:**
  - `POST /api/garmin/sync` fetches the activity list (or schedules `alarm()`), ingests at most a Free-Tier-safe batch per invocation/alarm tick, serializes `rate_limited` + `has_more`, filters negative Garmin sentinels, handles HTTP `204`, sanitizes `activity_name`, and never overwrites `polar_h10` HRV/RHR.
  - Strava OAuth callback validates `state` cookie + `activity:write` scope; `uploadFitToStrava` short-circuits already-`'uploaded'` rides, retries once on HTTP `401` token refresh, and queues pending retries via DO alarm.
  - Use `packages/core-wasm` only for FIT binary decoding when importing external Garmin FITs (never for indoor rides already summarized by `trainer-bridge`).
- **Non-Goals:** No MCP tools yet.
- **Verification:**
  ```bash
  npm --workspace apps/worker run typecheck
  npm --workspace apps/worker run test
  ```

---

## PR 2.5 — Remote Stateless MCP Server (`@modelcontextprotocol/sdk`) & OAuth 2.1

- **Goal:** Replace 3,200+ LOC of hand-rolled MCP JSON-RPC + OAuth with official `@modelcontextprotocol/sdk` Streamable HTTP mounted at `/mcp`, reusing `packages/contracts` JSON Schemas.
- **Allowed Files:**
  - `apps/worker/src/mcp/**`, `apps/worker/test/mcp_*.test.ts`
- **Implementation Details:**
  - Full read & write tool parity with `docs/MCP_SPEC.md` (consolidating duplicate `coaching_note`/`memory_note` aliases cleanly).
  - Atomic `schedule_batch` inside `UserVaultDO` SQLite transaction (accurate intra-batch `dry_run`, zero partial commits).
  - OAuth 2.1 PKCE + DCR with dynamic per-request consent CSP `form-action` allowing the validated `redirect_uri`, CR/LF rejection, and full CSRF parameter binding.
  - Real MCP client integration tests in `workerd`.
- **Non-Goals:** No production cutover yet.
- **Verification:**
  ```bash
  npm --workspace apps/worker run typecheck
  npm --workspace apps/worker run test
  ```

---

## PR 2.6 — D1 → `UserVaultDO` Data Migration Tool, Parity Check & Production Cutover

- **Goal:** Safely migrate existing production D1 user data into per-user `UserVaultDO` SQLite databases with full row-count verification, cut over deployment to `apps/worker`, and remove `crates/paincave-worker`.
- **Allowed Files:**
  - `scripts/migrate-d1-to-do.ts` (new, idempotent + `--dry-run` + per-table row-count & checksum report)
  - `.github/workflows/deploy.yml`, `crates/paincave-cli/src/{verify,wrangler}.rs`, `Cargo.toml`
  - Delete `crates/paincave-worker/**` (only after cutover verification succeeds!)
- **Implementation Details:**
  - Migration script reads each user's rows from legacy D1, posts idempotent upsert batches into `UserVaultDO` (authenticated by one-time admin migration secret), and verifies exact row counts + latest PMC/ride checksums before reporting `OK`.
  - Keep R2 object keys (`users/{user_id}/...`) 100% unchanged—zero R2 migration needed!
  - Update `verify.sh --strict` and `deploy.yml` to build/test/deploy `apps/worker` (cutting deploy build time from ~35s WASM to ~2s JS).
- **Acceptance Criteria:**
  - Dry-run & local D1 → DO migration test passes with 100% row-count parity.
  - Full E2E (`trainer-bridge --mock` + `apps/worker` in `workerd` + `apps/web` Playwright) passes cleanly.
  - `./scripts/verify.sh --strict` passes cleanly.
- **Verification:**
  ```bash
  npm --workspace apps/worker run test
  npm --workspace apps/web run test:e2e
  ./scripts/verify.sh --strict
  ```
