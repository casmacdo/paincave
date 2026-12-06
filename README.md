# PainCave

A pure-Rust multi-sport training platform connecting a **Linux basement trainer setup** (Wahoo KICKR v5 + Polar H10) to a **Cloudflare Free Tier cloud hub** (`workers-rs` + Leptos WASM PWA + D1 + R2) and **Remote MCP for workout planning and activity analysis**.

## Architecture at a Glance

```text
[Remote MCP Clients: Planning & Analysis (Claude / ChatGPT / Gemini)]
       │  Stateless Remote MCP (OAuth 2.1 / Bearer)
       ▼
[Cloudflare Worker (crates/paincave-worker — workers-rs) — $0/mo]
  ├── REST API (/api/*) + Stateless MCP Server (/mcp)
  ├── D1 (SQLite): thresholds, workouts, calendar, rides, laps, peaks, PMC, biometrics, notes
  ├── R2: raw .fit files & deterministic .zwo/.erg/.fit exports
  ├── Static Assets: Leptos CSR WASM PWA (crates/paincave-web via Trunk)
  └── Outbound Strava .fit upload & Garmin Connect personal sync
       ▲  HTTPS (idempotent ride_uuid + retry queue)
       │
[Basement Linux PC]
  ├── Chrome PWA (stateless live UI, calendar, analytics)
  │       ▲  ws://127.0.0.1:8765/ws
  └── trainer-bridge (crates/trainer-bridge — Rust single binary via systemd)
          ├── 1Hz workout engine & ERG spiral-of-death guard
          ├── Crash-safe SQLite ride log & paincave-core .fit encoder
          └── TrainerTransport: MockTransport | BleTransport (zbus + ftms)
                  └── KICKR v5 + Polar H10
```

Workspace crates:
- `crates/paincave-core` — Shared domain logic (`wasm32`-compatible): physiology (NP, IF, TSS, MMP, CP/W', PMC, running metrics), workout flattening/guardrails/`.zwo`/`.erg`, binary `.FIT` reader/writer/ZIP unwrap, GPX routes, archive CSV/JSON normalization, WebCrypto-compatible HMAC/SHA-256 helpers.
- `crates/trainer-bridge` — Basement Linux daemon owning 1Hz trainer control, local SQLite recording, and retryable upload queue.
- `crates/paincave-worker` — Pure-Rust Cloudflare Worker (`workers-rs` + `worker-build`) compiled to `wasm32-unknown-unknown`.
- `crates/paincave-web` — Pure-Rust Leptos 0.8 CSR frontend (`wasm32-unknown-unknown` + Trunk + zero-Node CSS).
- `crates/paincave-cli` — Pure-Rust CLI (`verify`, `next-task`, `update-task`, `verify-task`, `prepare-wrangler-config`, `import-archive`, `watch-basement`, `sim-e2e`).

## Documentation

- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — System design, WebSocket/HTTP protocols, auth, hardware & failure modes
- [docs/DATA_MODEL.md](docs/DATA_MODEL.md) — D1 SQLite schema, R2 layout, JSON workout spec, and physiological math
- [docs/MCP_SPEC.md](docs/MCP_SPEC.md) — MCP tools, physiological guardrails, and training notes
- [docs/DEPLOYMENT.md](docs/DEPLOYMENT.md) — Cloudflare Free Tier & Basement Linux deployment runbook
- [docs/PLAN.md](docs/PLAN.md) — Phased implementation roadmap
- [docs/UI_STYLE_GUIDE.md](docs/UI_STYLE_GUIDE.md) — Attention, journey, progressive disclosure, and Apple-inspired UI rules

## Quick Commands

```bash
# View roadmap status and next unblocked task
cargo run -q -p paincave-cli -- next-task --all
cargo run -q -p paincave-cli -- next-task

# Run full workspace verification gate (hygiene, DAG, SQLite migrations, fmt, clippy, tests, WASM builds)
./scripts/verify.sh --strict

# Run vertical two-user E2E simulation (Wrangler local D1/R2 + trainer-bridge 60x mock + 15 assertions)
./scripts/sim-e2e.sh

# Build frontend PWA and Cloudflare Worker bundle
(cd crates/paincave-web && trunk build --release)
(cd crates/paincave-worker && worker-build --release)
```
