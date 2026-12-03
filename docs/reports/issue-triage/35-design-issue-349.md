# Status of design issue #349

Issue: #349 "Design: deterministic idea dispatcher, leased tasks and worktrees, supervised fleetd" (open, 0 comments).

## Sources checked

- Run branch: `fleet/issue-triage` at `0c612a4b`. It contains no `fleetd` code (`git grep fleetd -- crates` finds 0 files outside launch oracles). `origin/main` at `602a6054` (v0.5.6) also has 0 files that name `fleetd`.
- Draft PR #360: head `fleet/fleetd-build` at `9c425820` (2026-12-01), base `main`. It is not merged into `main`. It has 815 commits and changes 3054 files.
- `gh pr diff 360 --name-only` fails with HTTP 406 (diff over 300 files). The file list comes from `git diff --name-only origin/main...origin/fleet/fleetd-build` on the fetched branch. The branch was not checked out.
- PR file paths below are on `origin/fleet/fleetd-build`. `fleetd/` means `crates/horch-core/src/fleetd/`.

## Proposed changes

| # | Proposed change | State | Evidence |
|---|---|---|---|
| C1 | `horch fleetd` runs under systemd with `WatchdogSec` | In PR #360 | `crates/horch-platform/src/linux/service.rs:34` (`WatchdogSec`), `:70-76` (`NOTIFY_SOCKET`, `WATCHDOG=1`). macOS: `crates/horch-platform/src/mac/service.rs:15` (LaunchAgents) |
| C2 | fleetd is the only ledger writer; agents and CLIs send requests | In PR #360 (partial evidence) | `fleetd/fleet_runtime/adapters/channel_client.rs:93-98` refuses requests from attempt processes. No code states or tests a single-writer rule. `crates/horch-core/src/taskledger/` still exists on the branch |
| C3 | Level-triggered reconcile every 5 s against ledger, herdr, `git worktree list` and disk | In PR #360 (partial) | `fleetd/fleet_runtime/domain/config.rs:169` (`pass_period_s: 5`), `fleetd/fleet_runtime/application/pass.rs:1056` (`reconcile_worktrees`), `fleetd/worktree_custody/adapters/git.rs:785` (`worktree list`). No use of herdr `session.snapshot` or `events.subscribe` found |
| C4 | Idea state machine `captured` to `merged`, plus `parked` and `cancelled` | In PR #360 | `fleetd/fleet_runtime/domain/ledger.rs:75`, `:212-216` (idea transitions) |
| C5 | One sub-orchestrator pane per idea, fresh process per phase, cap `max_sub_orchestrators` (4) | In PR #360 (partial) | `fleetd/ideas/application/sub_orchestrators.rs:26` (persona `idea-lead`), `:59-60` (attempt id per phase). No `max_sub_orchestrators` setting found in `fleetd/fleet_runtime/domain/config.rs` |
| C6 | Approval gate: `approval.json` with assumptions hash; `horch idea approve` refuses inside a fleet attempt | In PR #360 | `fleetd/fleet_runtime/application/handlers_idea.rs:236`, `fleetd/ideas/application/approval.rs:227` (`check_i7`), `crates/horch/src/cmd/idea/mod.rs:105` (refusal) |
| C7 | Ideas idle for 7 days are parked | In PR #360 | `fleetd/fleet_runtime/domain/config.rs:210` (`park_after_days: 7`) |
| C8 | Push dispatch to idle named workers | In PR #360 | `fleetd/fleet_runtime/application/pass.rs:1697` (`push_launch`), `fleetd/fleet_runtime/application/jobs.rs:92` (`Kind::Push`) |
| C9 | Claim is a lease with expiry, renewed only by earned activity | In PR #360 | `fleetd/task_execution/adapters/leases_store.rs:12-13` (`expires_at`, `renew_basis`) |
| C10 | Waits capped by `max_wait_s` | In PR #360 | `fleetd/task_execution/domain/waits.rs:43`, `:87` |
| C11 | Stall ladder: nudge, restart, re-queue | In PR #360 | `fleetd/task_execution/application/stall.rs`, `fleetd/fleet_runtime/application/pass.rs:1890`, `:2041-2093` (`ladder_step`) |
| C12 | Done means `result.json` exists and acceptance checks pass | In PR #360 | `fleetd/task_execution/adapters/result_reader.rs:12`, `fleetd/task_execution/application/ingest.rs:180` |
| C13 | Stop hooks block an agent from ending without a result | In PR #360 | `crates/horch-core/src/harness/claude.rs:455`, `crates/horch-core/src/harness/antigravity.rs:97`, `fleetd/worker_profiles/adapters/conformance_runner.rs:553` |
| C14 | Workers run in exec mode by default (`claude -p` stream-json, `codex exec --json`) | In PR #360 | `crates/horch-core/src/harness/codex.rs:1336` (`exec --json`), `crates/horch-core/src/harness/claude.rs:189` (`stream-json`), `crates/horch-core/src/harness/launch.rs:3171` (`mode: exec`) |
| C15 | All hand-off files written atomically (temp file, then rename) | In PR #360 | `fleetd/fleet_runtime/adapters/channel_client.rs:274`, `fleetd/fleet_runtime/adapters/job_result_file.rs:70` |
| C16 | Worktree registered in the ledger before creation; states `reserved` to `removed`, plus `orphaned` and `rescued` | In PR #360 | `fleetd/fleet_runtime/adapters/sqlite.rs:224` (`drop_reserved`), `:1169-1174` (state transitions), `fleetd/fleet_runtime/application/pass.rs:3021` (I6 reserved check) |
| C17 | Orphaned worktree work saved to `refs/horch/rescue/...` with a temporary `GIT_INDEX_FILE` | In PR #360 | `fleetd/worktree_custody/application/rescue_refs.rs:344`, `fleetd/worktree_custody/adapters/git.rs:451` (`with_index_file`) |
| C18 | Worktree disk budget, default 20 GB | In PR #360 | `fleetd/fleet_runtime/domain/config.rs:189` (`worktree_disk_budget_gb: 20`) |
| C19 | Per-worker config isolation: `CLAUDE_CONFIG_DIR`, `--strict-mcp-config`, `CLAUDE_CODE_AUTO_COMPACT_WINDOW`, `CODEX_HOME`, `model_auto_compact_token_limit` | Built on main | Run branch: `crates/horch-core/src/harness/claude.rs:169`, `:470`, `crates/horch-core/src/harness/codex.rs:185`, `:756`, `crates/horch-core/src/harness/trust.rs:43` |
| C20 | Codex `writable_roots`, `agy` isolated HOME, 256k context budget | In PR #360 | `crates/horch-core/src/harness/codex.rs:783`, `fleetd/worker_profiles/adapters/conformance_runner.rs:240`, `fleetd/task_execution/domain/context_limit.rs:3` (`256_000`) |
| C21 | Docs sync mirrors each agent CLI's documentation | In PR #360 | New crate `crates/agent-docs-sync/` (18 files), `crates/horch/src/cmd/docscmd.rs:4`, `crates/horch/src/cmd/fleetd.rs:1297`. Main has only `crates/herdr-docs-sync/` |
| C22 | Conformance tests fail when a flag or hook the fleet depends on changes | In PR #360 | `fleetd/worker_profiles/application/conformance.rs`, `fleetd/worker_profiles/adapters/conformance_runner.rs`, `fleetd/fleet_runtime/domain/config.rs:155` (`conformance` job) |
| C23 | fleetd checks invariants I1 to I7 on every pass | In PR #360 (partial evidence) | `fleetd/fleet_runtime/application/pass.rs:1360` (`check_invariants`), `:1380-1382` (I1, I4), `:2006` (I2), `:3011` (I6), `fleetd/ideas/application/approval.rs:227` (I7). No I3 or I5 label found by `git grep` |
| C24 | Phase 0: tests that reproduce today's failures | In PR #360 | 90 changed files under `crates/horch-e2e/tests/`, 14 under `crates/horch-e2e/expected-failures/` |

Counts: 1 built on main (C19). 23 in PR #360 (C1 to C18, C20 to C24), of which 4 have partial evidence (C2, C3, C5, C23). 0 not started.

The 4 partial rows name these gaps: no stated single-writer rule (C2), no herdr `session.snapshot` or `events.subscribe` use (C3), no `max_sub_orchestrators` cap (C5), and no I3 or I5 label (C23). The PR can implement them under other names. This report did not read the design doc to confirm the I3 and I5 definitions.

## Verdict

**VALID.** The design still applies. Nearly all of it exists, but only on draft PR #360, which is not merged into `main`. `main` has only the per-worker config isolation (C19).

Worth fixing: yes
Value: high
Effort: large
Reason: The design removes the fleet's known failure modes, but it needs the 815 commits of draft PR #360 to land on `main`.

## Recommendation

Keep #349 open and link it to PR #360. Close #349 when PR #360 merges, after a check of the 4 partial rows (C2, C3, C5, C23) on the merged code.
