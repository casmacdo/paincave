# PainCave Modernization Roadmap & Copilot Handoff Playbook

This directory contains PR-sized, self-contained implementation plans designed to be handed directly to **GitHub Copilot coding agents** (or VS Code Copilot agents), while a **reviewing/orchestrating agent** validates, reviews, and merges each PR.

## Why Markdown Plans in `docs/roadmap/`?

- **Versioned & directly readable by Copilot:** Once committed to `main`, both GitHub.com Copilot Coding Agents (via Issues) and local VS Code Copilot agents read these files directly—zero copy-paste drift.
- **Small PR packets = high quality & low token burn:** Each phase is sliced into focused PRs (~300–800 LOC diff, explicit file allowlist, explicit non-goals, exact verification commands). Never assign an entire phase to a single Copilot run.
- **Zero-downtime Strangler Fig:** `main` remains deployable and production-working after every single PR. Cutover happens in its own dedicated PR only after full parity tests pass.

## Roadmap Overview ($0/month Cloudflare Free Tier)

| Phase | Plan File | Goal | PRs |
|---|---|---|---|
| **Phase 0** | [01-contracts-and-codegen.md](01-contracts-and-codegen.md) | Generate TS types + JSON Schemas from `paincave-core`, tiny `wasm-pack` FIT/metrics pkg, fast vs strict verify gates | PR 0.1 – 0.3 |
| **Phase 1** | [02-frontend-react-vite.md](02-frontend-react-vite.md) | Strangler-fig PWA migration: `crates/paincave-web` (Leptos) → `apps/web` (Vite + React + TS + Tailwind + uPlot + MapLibre + Playwright) | PR 1.1 – 1.6 |
| **Phase 2** | [03-worker-ts-do-sqlite.md](03-worker-ts-do-sqlite.md) | Worker migration: `crates/paincave-worker` (`workers-rs` + shared D1) → `apps/worker` (TS + Hono + **Per-User Durable Object SQLite** + Better Auth + `@modelcontextprotocol/sdk` + real `workerd` tests) | PR 2.1 – 2.6 |
| **Phase 3** | [04-virtual-rides-street-view.md](04-virtual-rides-street-view.md) | $0 Virtual Rides: Mapillary + Panoramax street-level imagery + MapLibre 3D terrain fallback driven by `trainer-bridge` | PR 3.1 – 3.4 |

**Dependency order:** `Phase 0` → `Phase 1` (highest immediate ROI, zero backend changes) → `Phase 2` → `Phase 3`. (`Phase 3` only requires `Phase 1`, so virtual rides can start right after `PR 1.6` if desired.)

**Never rewrite:** `crates/trainer-bridge` (Rust) and `crates/paincave-core` (Rust). They are already in the ideal language for real-time BLE/ERG control, crash-safe local SQLite recording, and deterministic FIT/physiology math.

---

## Recommended Handoff Workflow (1 Command Per Phase)

All 19 PR packets (`R0-01`..`R3-04`) are registered in `automation/tasks.json` and wired into `scripts/copilot-phase.sh`.

1. **Dry-run (optional sanity check):**
   ```bash
   ./scripts/copilot-phase.sh R0 --dry-run
   ```
2. **Run an entire phase unattended in your terminal:**
   ```bash
   ./scripts/copilot-phase.sh R0
   ```
   The runner creates branch `roadmap/phase-R0`, executes **one fresh `copilot -p ... --allow-all-tools --autopilot` session per PR packet** (with `git push` and `wrangler deploy` blocked at the CLI permission layer), runs `./scripts/verify-task.sh` + `./scripts/verify.sh` automatically, retries up to 3× with failure logs attached, commits each passing packet safely without touching pre-existing untracked files, and halts cleanly when the phase finishes.
3. **Hand the finished branch to the Orchestrator Agent:**
   Tell the orchestrator: *"Review, validate, and merge `roadmap/phase-R0`."*
   Once merged, run `./scripts/copilot-phase.sh R1` (and optionally `R2` in a second `git worktree` in parallel).

### Manual Single-PR Prompt Template (Optional)

If you ever want to run a single PR packet manually instead of using `scripts/copilot-phase.sh`:

```text
Implement PR <X.Y> as specified in `docs/roadmap/<plan-file>.md` (section "PR <X.Y>").

Rules:
- Read `AGENTS.md` and `docs/roadmap/README.md` first.
- Modify ONLY the files listed in the PR packet's "Allowed Files".
- Respect all "Non-Goals" — do not touch unrelated crates, migrations, or untracked files.
- Keep every source file under ~400 LOC; prefer boring standard libraries over hand-rolled code.
- Maintain French-first (`fr-CA` default) and English (`en`) localization for every UI string.
- Run every command in the PR packet's "Verification" section and include the exact output in the PR description.
```

---

## Global Invariants (Every Copilot PR Must Satisfy)

1. **Zero Basement Dev / Daemon Owns Real-Time Control:** `crates/trainer-bridge` stays the single Rust binary owning 1Hz ERG/SIM control, BLE, and local SQLite recording.
2. **Cloudflare Free Tier Safe ($0/month):**
   - Workers Free: 100k req/day, 10ms CPU/fetch, 50 subrequests/fetch, 3 MB compressed Worker cap.
   - Durable Objects SQLite Free: 100k req/day, 5M row reads/day, 100k row writes/day, 5 GB total storage.
   - R2 Free: 10 GB storage, zero egress.
   - Never run heavy multi-MB FIT unzipping or multi-activity Garmin loops in a single Worker request—parse client/bridge-side or chunk 1 activity per DO Alarm tick.
3. **French-First Localization (`fr-CA` default, `en` secondary):** Zero hardcoded English strings in user-facing UI, errors, chart labels, or `aria-label`s.
4. **Strict Types & Safety:**
   - Rust: `unsafe_code = "forbid"`, zero `.unwrap()`/`.expect()` in production code.
   - TypeScript: `"strict": true`, zero `any`, zero `as unknown as`, generated `Env` via `wrangler types`, `satisfies ExportedHandler<Env>`.
5. **Public Repo Hygiene:** Never commit personal home paths, emails, real Cloudflare account/D1 IDs, `.dev.vars`, `wrangler.local.jsonc`, or real athlete data.
6. **File-Size Discipline:** Target ≤ 400 LOC per source file. Split by domain seam before a file crosses 500 LOC.

---

## Orchestrator Validation Checklist (Run Before Every Merge)

Before approving/merging any Copilot PR, the orchestrator verifies:
- [ ] Diff touches only the PR packet's allowed files and respects all non-goals.
- [ ] All PR-specific unit, integration (`workerd` / `cargo test`), and E2E (`Playwright`) checks pass locally.
- [ ] Zero DTO/schema drift (`packages/contracts/generated` clean), zero missing `fr-CA`/`en` i18n keys, zero `any`/`.unwrap()` regressions.
- [ ] `./scripts/verify.sh --strict` (including secret/PII scan) passes cleanly on the merged result.
- [ ] `main` remains deployable with zero downtime.
