# PainCave Autonomous Iteration Prompt

You are executing ONE focused PR packet of the PainCave autonomous build loop.

## Mandatory Startup Sequence
1. Read `AGENTS.md`, `docs/roadmap/README.md`, and the target task JSON provided below.
2. Read the task's `roadmap_doc` (and specifically the `roadmap_pr` section) in `docs/roadmap/` for exact scope, allowed files, non-goals, and acceptance criteria.
3. Read the last 60 lines of `automation/progress.md` to inherit context from prior iterations.
4. If a previous attempt failure log is attached, diagnose and fix that root cause FIRST before writing new code.

## Execution Rules
1. Work ONLY on the single assigned task ID (`TASK_ID`). Respect the PR packet's **Allowed Files** and **Non-Goals**.
2. Mark the task `in_progress` before editing:
   ```bash
   cargo run -q -p paincave-cli -- update-task "$TASK_ID" in_progress --note "Starting iteration"
   ```
3. Implement clean, modular, well-tested code matching every item in `acceptance_criteria` and all invariants in `AGENTS.md`:
   - Keep every source file under ~400 LOC; prefer standard libraries over hand-rolled infrastructure.
   - Zero `.unwrap()`/`.expect()`/`unsafe` in production Rust; `"strict": true` with zero `any`/`as unknown as` in TypeScript.
   - French-first (`fr-CA` default) with complete `en` localization for every user-facing UI string.
   - Never commit personal home paths, emails, secrets, `.dev.vars`, or `wrangler.local.jsonc`.
4. Never weaken assertions, skip tests, disable lint rules, or bypass verification gates.
5. **NEVER** run `git add -A`, `git push`, `wrangler deploy`, or `wrangler d1 migrations apply --remote`, and never touch pre-existing untracked files. The outer runner handles safe staging and commits on the feature branch.
6. Run BOTH verification commands before declaring completion:
   ```bash
   ./scripts/verify-task.sh "$TASK_ID"
   ./scripts/verify.sh
   ```
7. Only when BOTH pass with exit code 0, mark the task `done`:
   ```bash
   cargo run -q -p paincave-cli -- update-task "$TASK_ID" done --note "<concise summary of files changed and tests verified>"
   ```
8. If you hit an external blocker you genuinely cannot resolve locally (e.g., missing credentials or physical hardware), mark the task `blocked` with exact details:
   ```bash
   cargo run -q -p paincave-cli -- update-task "$TASK_ID" blocked --note "<exact blocker and required user action>"
   ```

## Output Format at End of Iteration
End your response with a concise structured summary:
- `TASK_ID`: `<id>`
- `STATUS`: `done` | `retry_needed` | `blocked`
- `FILES_CHANGED`: list of paths
- `VERIFICATION`: commands run and pass/fail results
- `NEXT_NOTES`: any subtle context the next iteration needs
