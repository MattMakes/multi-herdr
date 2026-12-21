# Map: parallel-map

## God files

- `crates/horch-core/src/taskledger/map.rs`, `crates/horch-core/src/taskledger/mod.rs`, `crates/horch-core/tests/all.rs`: break down (in 01) — splitting the 2,063-line `map.rs` on `fleet/run-board` into `map/{mod,own,report}.rs`, scaffolding `contention/{mod,causes,god_files,git_history,ledger_history,grouping}.rs` and `group.rs`, and pre-registering all 9 `tests/parallel_map/*.rs` stubs lets 07–12 run in parallel in Wave 2 and 14–18 run in parallel in Wave 3 with zero file overlap.
- `crates/horch/src/cmd/taskledger/queue_cmd.rs`, `crates/horch/src/cmd/taskledger/mod.rs`, `crates/horch/src/cmd/taskledger/claim_cmd.rs`, `crates/horch/tests/all.rs`: break down (in 02) — `taskledger.rs` was already split into `crates/horch/src/cmd/taskledger/` by `run-facts`, but `queue_cmd.rs` is still 1,379 lines (holding `add_map` alongside 11 other queue commands), `mod.rs` is 1,253 lines, and `claim_cmd.rs` is 884 lines; extracting `map_cmd.rs` and `group_cmd.rs` inside `cmd/taskledger/` (updating `rb_f03`, the `taskledger/` row in `docs/architecture.md`, and both CLI test registrations) lets 19 and 20 run in parallel in Wave 4 without ever touching `mod.rs`, `queue_cmd.rs`, or `claim_cmd.rs` again.
- `crates/horch-core/src/taskledger/tasks.rs` (2,813 lines): leave — 01 adds `NewTask` fields and `refresh` root plumbing in Wave 1 and 12 updates `Task::uses_worktree()` / `Board::wait` (reusing existing `wait_reason.rs`) in Wave 2 (1 serial dependency edge; splitting `tasks.rs` would widen blast radius without unlocking any additional parallel ticket).
- `crates/horch-core/src/taskledger/finish/mod.rs` (1,385 lines): leave — 12 adds only `group_name` to `WorktreeRow` in Wave 2 and 17 builds shared-worktree finish in `finish/group.rs` plus `finish/mod.rs` in Wave 3 (strictly ordered by schema dependency `12 -> 17`, so no parallel tickets collide on it).
- `CHANGELOG.md`: leave — a single release-history file cannot be split; 03 introduces `changelog.d/` fragments, migrates the existing 40 `## Unreleased` lines on `fleet/run-board` into `changelog.d/run-board-unreleased.md`, and updates line 3's HTML comment so no later ticket (including 23) needs to touch `CHANGELOG.md` again.

## Worktree groups

*(Information only — installed `horch` does not yet run shared-worktree groups, so these notes record how this map would share worktrees once Part D lands: 18 worktrees instead of 23, saving 5 worktrees and 5 cold builds.)*

- group `contention-split`: 07, 08, 09, 10 — all 4 tasks are blocked only by break-down ticket 01, own disjoint files under `crates/horch-core/src/taskledger/contention/` and `tests/parallel_map/`, have narrow `parallel_map::*` checks, and fit `MAX_GROUP_SIZE = 4` (4 workers in 1 worktree, saving 3 worktrees and 3 cold Cargo `target/` builds).
- group `shared-worktree-runtime`: 16, 17 — both tasks are blocked only by 12, own disjoint Part D runtime files (`git.rs` + `broker.rs` + `group.rs` vs `finish/*.rs`), and share 1 `horch-core` build cache (2 workers in 1 worktree, saving 1 worktree).
- group `wave1-intake-docs`: 05, 06 — both are Wave-1 non-Rust tasks with disjoint `Own` paths (`skills/skill-intake/` vs `GLOSSARY.md` + `docs/adr/`) and neither unblocks Wave 2 (2 workers in 1 worktree, saving 1 worktree).
- isolated (01, 02): break-down tasks (Disqualifier #1) — must run alone and land before downstream work starts.
- isolated (03, 04): fast Wave-1 tasks with asymmetric downstream urgency (Disqualifier #8) — 03 unblocks 13 and 04 unblocks 11.
- isolated (11, 13, 14, 15, 19, 20, 21): distinct blocker sets across their waves (Disqualifier #2), so each starts as soon as its own blockers land; note that if 14, 16, and 17 land together, 19 and 20 could optionally share 1 `horch` CLI worktree (`cmd/taskledger/map_cmd.rs` vs `cmd/taskledger/group_cmd.rs`).
- isolated (12, 18): heavy workspace rebuild triggers (Disqualifier #7) — 12 changes core `model.rs`/`schema.rs`/`tasks.rs` types and 18 edits `teammates/` + `skills/` (triggering `build.rs` re-embed and oracle checks), which would stall siblings behind Cargo's build lock.
- isolated (22, 23): exclusive (`Parallel: no`, Disqualifier #4) and full-workspace gate / live check (Disqualifier #3); ticket 23 requires a 3600 s check timeout (`horch ledger set-check ... --timeout 3600`).

| # | Title | Blocked by | Wave |
|---|---|---|---|
| 01 | [Split map.rs and scaffold taskledger::contention, taskledger::group, and parallel_map test seams](01.md) |  | 1 |
| 02 | [Extract map_cmd.rs and group_cmd.rs inside cmd/taskledger/ and add add-map --dry-run --json](02.md) |  | 1 |
| 03 | [Changelog fragments (changelog.d/), fragment lint, release assembly, and CI wiring](03.md) |  | 1 |
| 04 | [Add folder Own reasons to horch workflow plan and ddd_fleet_gate1](04.md) |  | 1 |
| 05 | [Migrate skill-intake repo_install and its tests to changelog.d/ fragments](05.md) |  | 1 |
| 06 | [Add parallel-map glossary terms and ADRs (0236, 0237, 0238, 0239)](06.md) |  | 1 |
| 07 | [Shared contention causes, serial chains, and transitive unblocked overlaps](07.md) | 01 | 2 |
| 08 | [Pure 3-source detect_god_files evidence engine and read-only task-ledger window loader](08.md) | 01 | 2 |
| 09 | [Single-pass offline --numstat git history scanner, atomic disk cache, and fallbacks](09.md) | 01 | 2 |
| 10 | [Pure propose_worktree_groups, automatic disqualifiers, size cap, and explicit overlap validation](10.md) | 01 | 2 |
| 11 | [Part B Own parser/validator, Breaks down and Worktree fields, MAP.md judgement parsers, and refresh enforcement](11.md) | 01, 04 | 2 |
| 12 | [Schema v15 WorktreeMode::Group, Board::wait and wait_reason concurrent group scheduling, and create-or-join group worktrees](12.md) | 01 | 2 |
| 13 | [Update AGENTS.md, .claude/skills, and writer/importer teammates for changelog.d/ fragments](13.md) | 03 | 2 |
| 14 | [Parallelism report, god-file and worktree-group judgements, sanitized fixtures, and before/after proof](14.md) | 07, 08, 09, 10, 11, 12 | 3 |
| 15 | [Align run-board Plan, Git, Loader, Check-in, Triage, and File deep dive with contention rules and shared worktrees](15.md) | 07, 08, 09, 12 | 3 |
| 16 | [Per-worker GIT_INDEX_FILE commit isolation, commit-time Own gate, and task-own add](16.md) | 12 | 3 |
| 17 | [Shared-worktree finish, dirty-sibling clean-HEAD snapshot check, commit-scoped sweeps, and group-close land](17.md) | 12 | 3 |
| 18 | [Update ticket-writer, C1 contract, orchestrate skill, and orchestrator briefing for judgements and shared worktrees](18.md) | 10, 11, 12 | 3 |
| 19 | [Wire parallelism report, god-file judgements, worktree groups, and --json into horch ledger add-map CLI](19.md) | 02, 14 | 4 |
| 20 | [Wire horch ledger task-own add, group land, and shared-worktree claim briefing CLI](20.md) | 02, 16, 17 | 4 |
| 21 | [Add By worktree Triage lanes, Check-in shared-worktree group badges, and workers_per_worktree to Run Board UI](21.md) | 15 | 4 |
| 22 | [Live check: 2 real workers in 1 shared worktree on a scratch repository](22.md) | 18, 19, 20 | 5 |
| 23 | [Parallel-map changelog fragment, KEYS closeout, and full workspace gate](23.md) | 05, 06, 13, 21, 22 | 6 |
