#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

if [[ $# -lt 1 ]]; then
  echo "Usage: ./scripts/verify-task.sh <TASK_ID>" >&2
  exit 1
fi

exec cargo run -q -p paincave-cli -- verify-task "$1"
