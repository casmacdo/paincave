#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

PAINCAVE_VERIFY_FAST=1 cargo run -q -p paincave-cli -- verify
cargo fmt --all -- --check
cargo test -q -p paincave-cli verify::
npm run typecheck
npm run test:unit
