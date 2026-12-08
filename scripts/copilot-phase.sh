#!/usr/bin/env bash
set -euo pipefail

# PainCave Unattended Copilot CLI Phase Runner
#
# Runs all pending tasks for a single roadmap milestone (R0, R1, R2, R3) on a
# dedicated git branch—one fresh `copilot -p` session per PR packet—verifying
# and safely committing each passing packet, with a circuit breaker on failures.
#
# Usage:
#   ./scripts/copilot-phase.sh R0 --dry-run
#   ./scripts/copilot-phase.sh R0
#   ./scripts/copilot-phase.sh R1 --model mai-code-2-flash --reasoning-effort max --max-continues 20

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

if [[ $# -lt 1 || "$1" == "-h" || "$1" == "--help" ]]; then
  cat <<'EOF'
Usage: ./scripts/copilot-phase.sh <R0|R1|R2|R3> [OPTIONS]

Options:
  --dry-run                Render the first task prompt and print the copilot command without executing
  --branch <name>          Git branch name (default: roadmap/phase-<PHASE>)
  --max-attempts <N>       Max consecutive failed attempts per task before halting (default: 3)
  --max-continues <N>      Max Copilot autopilot continuations per task (default: 15)
  --model <name>           Copilot CLI --model override (default: COPILOT_MODEL or 'mai-code-2-flash')
  --reasoning-effort <lvl> Copilot CLI --reasoning-effort level (default: COPILOT_REASONING_EFFORT or 'max')
  --no-commit              Do not auto-commit passing tasks on the phase branch
EOF
  exit 0
fi

PHASE="$1"
shift

case "$PHASE" in
  R0|R1|R2|R3) ;;
  *)
    echo "ERROR: Invalid phase '$PHASE'. Expected one of: R0, R1, R2, R3" >&2
    exit 1
    ;;
esac

DRY_RUN=0
AUTO_COMMIT=1
BRANCH="roadmap/phase-${PHASE}"
MAX_ATTEMPTS=3
MAX_CONTINUES=15
MODEL="${COPILOT_MODEL:-mai-code-2-flash}"
REASONING_EFFORT="${COPILOT_REASONING_EFFORT:-max}"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --dry-run) DRY_RUN=1; shift ;;
    --no-commit) AUTO_COMMIT=0; shift ;;
    --branch)
      if [[ $# -lt 2 ]]; then echo "Missing value for --branch" >&2; exit 1; fi
      BRANCH="$2"; shift 2 ;;
    --max-attempts)
      if [[ $# -lt 2 ]]; then echo "Missing value for --max-attempts" >&2; exit 1; fi
      MAX_ATTEMPTS="$2"; shift 2 ;;
    --max-continues)
      if [[ $# -lt 2 ]]; then echo "Missing value for --max-continues" >&2; exit 1; fi
      MAX_CONTINUES="$2"; shift 2 ;;
    --model)
      if [[ $# -lt 2 ]]; then echo "Missing value for --model" >&2; exit 1; fi
      MODEL="$2"; shift 2 ;;
    --reasoning-effort)
      if [[ $# -lt 2 ]]; then echo "Missing value for --reasoning-effort" >&2; exit 1; fi
      REASONING_EFFORT="$2"; shift 2 ;;
    *) echo "Unknown flag: $1" >&2; exit 1 ;;
  esac
done

if [[ "$DRY_RUN" -eq 0 ]] && ! command -v copilot >/dev/null 2>&1; then
  echo "ERROR: 'copilot' CLI not found in PATH." >&2
  exit 1
fi

mkdir -p automation/logs

# Snapshot pre-existing untracked files so auto-commit NEVER stages user scratch/docs files.
PREEXISTING_UNTRACKED_FILE="$(mktemp)"
trap 'rm -f "$PREEXISTING_UNTRACKED_FILE"' EXIT
git ls-files --others --exclude-standard | sort > "$PREEXISTING_UNTRACKED_FILE"

safe_git_stage() {
  git add -u
  while IFS= read -r rel_path; do
    [[ -z "$rel_path" ]] && continue
    if ! grep -Fxq "$rel_path" "$PREEXISTING_UNTRACKED_FILE"; then
      git add -- "$rel_path"
    fi
  done < <(git ls-files --others --exclude-standard)
}

if [[ "$DRY_RUN" -eq 0 ]]; then
  CURRENT_BRANCH="$(git rev-parse --abbrev-ref HEAD)"
  if [[ "$CURRENT_BRANCH" != "$BRANCH" ]]; then
    if git show-ref --verify --quiet "refs/heads/$BRANCH"; then
      echo "==> Switching to existing branch $BRANCH"
      git checkout "$BRANCH"
    else
      echo "==> Creating branch $BRANCH from $CURRENT_BRANCH"
      git checkout -b "$BRANCH"
    fi
  fi
fi

LAST_TASK_ID=""
CONSECUTIVE_FAILURES=0
LAST_FAIL_LOG=""
MAX_ITERATIONS=30

CLI_BIN="$REPO_ROOT/target/debug/paincave-cli"

for ((iter = 1; iter <= MAX_ITERATIONS; iter++)); do
  echo ""
  echo "========================================================================"
  echo " PainCave Copilot Phase Runner — Phase $PHASE (Iteration $iter)"
  echo "========================================================================"

  cargo build -q -p paincave-cli
  ALL_DONE="$("$CLI_BIN" next-task --milestone "$PHASE" --field done)"
  TASK_ID="$("$CLI_BIN" next-task --milestone "$PHASE" --field id)"
  TASK_TITLE="$("$CLI_BIN" next-task --milestone "$PHASE" --field title)"
  ROADMAP_DOC="$("$CLI_BIN" next-task --milestone "$PHASE" --field roadmap_doc)"
  NEXT_JSON="$("$CLI_BIN" next-task --milestone "$PHASE" --json)"

  if [[ "$ALL_DONE" == "true" ]]; then
    echo ""
    echo "========================================================================"
    echo " Phase $PHASE COMPLETE on branch: $BRANCH"
    echo " Next step: Tell your orchestrator agent:"
    echo "   \"Review, validate, and merge $BRANCH\""
    echo "========================================================================"
    exit 0
  fi

  if [[ -z "$TASK_ID" ]]; then
    echo "==> No unblocked tasks remain in phase $PHASE (dependencies unmet or task blocked)." >&2
    "$CLI_BIN" next-task --milestone "$PHASE" --all || true
    exit 2
  fi

  if [[ "$TASK_ID" != "$LAST_TASK_ID" ]]; then
    LAST_TASK_ID="$TASK_ID"
    CONSECUTIVE_FAILURES=0
    LAST_FAIL_LOG=""
  fi

  ATTEMPT=$((CONSECUTIVE_FAILURES + 1))
  PROMPT_FILE="automation/logs/prompt-${TASK_ID}-attempt-${ATTEMPT}.md"
  RUN_LOG="automation/logs/run-${TASK_ID}-attempt-${ATTEMPT}.log"
  VERIFY_LOG="automation/logs/verify-${TASK_ID}-attempt-${ATTEMPT}.log"

  {
    cat automation/PROMPT_AUTONOMOUS.md
    echo ""
    echo "---"
    echo "## Assigned Task (\`TASK_ID=$TASK_ID\`, Phase \`$PHASE\`, Attempt $ATTEMPT/$MAX_ATTEMPTS)"
    echo '```json'
    echo "$NEXT_JSON"
    echo '```'
    if [[ -n "$ROADMAP_DOC" && -f "$ROADMAP_DOC" ]]; then
      echo ""
      echo "## Phase Plan Reference (\`$ROADMAP_DOC\`)"
      cat "$ROADMAP_DOC"
    fi
    if [[ -f automation/progress.md ]]; then
      echo ""
      echo "## Recent Progress Log"
      tail -n 60 automation/progress.md
    fi
    if [[ -n "$LAST_FAIL_LOG" && -f "$LAST_FAIL_LOG" ]]; then
      echo ""
      echo "## Previous Attempt Failure Output (Fix This Root Cause First)"
      echo '```text'
      tail -n 120 "$LAST_FAIL_LOG"
      echo '```'
    fi
  } > "$PROMPT_FILE"

  COPILOT_ARGS=(
    --allow-all-tools
    --autopilot
    --no-ask-user
    --max-autopilot-continues "$MAX_CONTINUES"
    --model "$MODEL"
  )
  if [[ -n "$REASONING_EFFORT" ]]; then
    COPILOT_ARGS+=(--reasoning-effort "$REASONING_EFFORT")
  fi
  COPILOT_ARGS+=(
    --deny-tool 'shell(git push:*)'
    --deny-tool 'shell(wrangler deploy:*)'
    --deny-tool 'shell(wrangler d1 migrations apply:*)'
  )

  echo "==> Task: $TASK_ID — $TASK_TITLE (attempt $ATTEMPT/$MAX_ATTEMPTS)"
  echo "    Branch: $BRANCH"
  echo "    Prompt: $PROMPT_FILE"

  if [[ "$DRY_RUN" -eq 1 ]]; then
    echo "==> --dry-run enabled: skipping Copilot execution."
    QUOTED_ARGS=""
    for arg in "${COPILOT_ARGS[@]}"; do
      if [[ "$arg" =~ [[:space:]\(\)\*\'\"\\] ]]; then
        QUOTED_ARGS+=" '${arg//\'/\'\\\'\'}'"
      else
        QUOTED_ARGS+=" $arg"
      fi
    done
    echo "    Command: copilot -p \"\$(cat $PROMPT_FILE)\"${QUOTED_ARGS}"
    exit 0
  fi

  PROMPT_TEXT="$(cat "$PROMPT_FILE")"
  set +e
  copilot -p "$PROMPT_TEXT" "${COPILOT_ARGS[@]}" 2>&1 | tee "$RUN_LOG"
  AGENT_RC=${PIPESTATUS[0]}
  set -e

  if [[ "$AGENT_RC" -ne 0 ]] && grep -Eiq 'Execution failed: Model .* is not available|reasoning.?effort|is not supported|Not authenticated|Please login|quota|rate.?limit|out of credits|insufficient.*credit|limit exceeded|token limit' "$RUN_LOG"; then
    echo "==> FATAL: Copilot CLI model/auth/quota error (leaving $TASK_ID unblocked)." >&2
    echo "    Try: ./scripts/copilot-phase.sh $PHASE --model auto   (or hand off to orchestrator)" >&2
    exit 6
  fi

  echo "==> Running post-iteration verification for $TASK_ID"
  set +e
  {
    ./scripts/verify-task.sh "$TASK_ID" && ./scripts/verify.sh
  } 2>&1 | tee "$VERIFY_LOG"
  VERIFY_RC=${PIPESTATUS[0]}
  set -e

  CUR_STATUS="$("$CLI_BIN" task-status "$TASK_ID")"
  if [[ "$CUR_STATUS" == "blocked" ]]; then
    echo "==> Agent marked $TASK_ID as BLOCKED. Halting for human review."
    exit 3
  fi

  if [[ "$AGENT_RC" -eq 0 && "$VERIFY_RC" -eq 0 ]]; then
    if [[ "$CUR_STATUS" != "done" ]]; then
      "$CLI_BIN" update-task "$TASK_ID" done --skip-verify \
        --note "Completed and verified by copilot-phase.sh (attempt $ATTEMPT)"
    fi
    if [[ "$AUTO_COMMIT" -eq 1 ]]; then
      safe_git_stage
      if ! git diff --cached --quiet; then
        git commit -m "feat($TASK_ID): $TASK_TITLE"
      fi
    fi
    CONSECUTIVE_FAILURES=0
    LAST_FAIL_LOG=""
    echo "==> Task $TASK_ID PASSED and committed on $BRANCH."
  else
    if [[ "$CUR_STATUS" == "done" ]]; then
      "$CLI_BIN" update-task "$TASK_ID" in_progress \
        --note "Reverted from done after post-iteration verification failure (attempt $ATTEMPT)"
    fi
    CONSECUTIVE_FAILURES=$((CONSECUTIVE_FAILURES + 1))
    if [[ "$AGENT_RC" -ne 0 ]]; then
      LAST_FAIL_LOG="$RUN_LOG"
    else
      LAST_FAIL_LOG="$VERIFY_LOG"
    fi
    echo "==> Attempt $ATTEMPT for $TASK_ID FAILED (agent_rc=$AGENT_RC, verify_rc=$VERIFY_RC)."
    if [[ "$CONSECUTIVE_FAILURES" -ge "$MAX_ATTEMPTS" ]]; then
      echo "==> CIRCUIT BREAKER TRIPPED after $MAX_ATTEMPTS consecutive failures on $TASK_ID."
      "$CLI_BIN" update-task "$TASK_ID" blocked \
        --note "Circuit breaker tripped after $MAX_ATTEMPTS failed attempts. See $LAST_FAIL_LOG"
      exit 4
    fi
  fi
done

echo "==> Reached MAX_ITERATIONS ($MAX_ITERATIONS). Inspect automation/tasks.json."
exit 5
