# Phase 0: Shared Contracts, Type/Schema Codegen & Verification Gates

**Goal:** Eliminate frontend/backend/MCP DTO drift forever by making `crates/paincave-core` the single source of truth for domain types, JSON Schemas, and client-side FIT/physiology WASM, while cutting inner-loop feedback time to <5 seconds.

**Prerequisite:** Current `main` passing `./scripts/verify.sh --strict`.

---

## PR 0.1 — Generate TypeScript Types & JSON Schemas from `paincave-core`

- **Goal:** Auto-generate TypeScript interfaces and JSON Schemas from `crates/paincave-core` so `apps/web`, `apps/worker`, and MCP tools share exact, compiler-checked contracts.
- **Allowed Files:**
  - `Cargo.toml`, `crates/paincave-core/Cargo.toml`, `crates/paincave-core/src/**` (derive attributes only; no behavior changes)
  - `crates/paincave-cli/src/main.rs`, `crates/paincave-cli/src/export_contracts.rs` (new)
  - `packages/contracts/package.json`, `packages/contracts/tsconfig.json`, `packages/contracts/generated/**` (new)
- **Implementation Details:**
  - Add optional `codegen` feature to `paincave-core` enabling `ts-rs` and `schemars` derives on `protocol.rs`, `workout/{schema,run_schema,strength_schema,guardrails}.rs`, `physiology/{metrics,pmc,running,cp}.rs`, and `routes/gpx.rs`.
  - Add `cargo run -p paincave-cli -- export-contracts` writing:
    - `packages/contracts/generated/types/*.ts` + barrel `index.ts` (all WS `BridgeCommand`/`BridgeEvent`, `RideUploadSummary`, `WorkoutSpec`/`RunWorkoutSpec`/`StrengthWorkoutSpec`, `RoutePayload`, `PowerZoneSeconds`, `HrZoneSeconds`, `QualityFlags`, etc.).
    - `packages/contracts/generated/schemas/*.json` (JSON Schemas for cycling/running/strength workout specs & constraints, ready for MCP & Zod/Ajv).
  - Keep generated output deterministic (sorted keys, stable formatting).
- **Non-Goals:** Do not change any runtime physiology, FIT, or protocol behavior; do not edit `trainer-bridge`, `paincave-worker`, or `paincave-web`.
- **Acceptance Criteria:**
  - `cargo run -p paincave-cli -- export-contracts` succeeds and is idempotent (`git diff --exit-code packages/contracts/generated`).
  - `packages/contracts` passes `tsc --noEmit` with `"strict": true`.
- **Verification:**
  ```bash
  cargo test -p paincave-core
  cargo run -p paincave-cli -- export-contracts
  git diff --exit-code packages/contracts/generated
  ./scripts/verify.sh
  ```

---

## PR 0.2 — Tiny `paincave-core-wasm` Package for Client-Side FIT & Physiology

- **Goal:** Expose FIT binary parsing, ZIP unwrapping, GPX parsing, and deterministic cycling/running ride metrics as a tiny `wasm-pack` npm package (`<150 KB` gzip) so browsers and `apps/web` can parse uploaded `.fit`/`.gpx` files locally without burning Cloudflare Worker Free Tier 10ms CPU.
- **Allowed Files:**
  - `Cargo.toml` (add workspace member `crates/paincave-core-wasm`)
  - `crates/paincave-core-wasm/**` (new)
  - `packages/core-wasm/**` (new build output/package wrapper + Vitest unit test)
- **Implementation Details:**
  - Thin `wasm-bindgen` facade over `paincave-core` exposing:
    - `parseFitAndComputeSummary(bytes: Uint8Array, thresholdsJson: string): string`
    - `parseGpxRoute(xml: string, fallbackName: string): string`
    - `validateAndFlattenWorkout(specJson: string, ftpWatts: number): string`
  - Build with `wasm-pack build --target bundler --release` + `wasm-opt -Oz`.
  - Add Vitest parity test comparing `paincave-core-wasm` output against `crates/paincave-core/fixtures/golden-ride.json` and `golden-running.json`.
- **Non-Goals:** Do not move `trainer-bridge` logic or HTTP/auth code into `paincave-core-wasm`.
- **Acceptance Criteria:**
  - Gzipped `.wasm` artifact is ≤ 200 KB (target < 150 KB).
  - Vitest parity test passes against golden fixtures.
- **Verification:**
  ```bash
  cargo clippy -p paincave-core-wasm --target wasm32-unknown-unknown -- -D warnings
  npm --workspace packages/core-wasm test
  ./scripts/verify.sh
  ```

---

## PR 0.3 — Fast Inner-Loop Gate vs Strict Pre-Merge Gate & File-Size Guard

- **Goal:** Give agents a <5s verification command during development while keeping `./scripts/verify.sh --strict` comprehensive before merge, and add a soft file-size guard to prevent 2,000-line god files from returning.
- **Allowed Files:**
  - `scripts/verify-fast.sh` (new)
  - `crates/paincave-cli/src/verify.rs`
  - `package.json` (root npm workspace config if added for `packages/` and `apps/`)
- **Implementation Details:**
  - `scripts/verify-fast.sh`: runs secret/PII scan + `cargo fmt --check` + targeted unit tests (and `npm run typecheck && npm run test:unit` once JS workspaces exist) in <5s, skipping `trunk`/`worker-build` release builds.
  - In `crates/paincave-cli/src/verify.rs`:
    - Add a non-blocking warning when any newly added/modified source file in `apps/` or `packages/` exceeds 450 LOC (hard fail > 800 LOC on new files in `apps/`/`packages/`).
    - Verify `packages/contracts/generated` is up-to-date when `--strict` is set.
- **Non-Goals:** Do not weaken any existing check in `scripts/verify.sh --strict`.
- **Acceptance Criteria:**
  - `./scripts/verify-fast.sh` finishes in <10s on warm cache.
  - `./scripts/verify.sh --strict` passes cleanly.
- **Verification:**
  ```bash
  ./scripts/verify-fast.sh
  ./scripts/verify.sh --strict
  ```
