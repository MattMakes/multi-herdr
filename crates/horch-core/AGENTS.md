# horch-core

## Purpose

The domain of horch: roster, harnesses, routing, executions, messaging, workspace, telemetry and the task ledger. `crates/horch` is the CLI over it.

## Ownership

- Every module that `src/lib.rs` lists. `docs/architecture.md` has 1 row per module with the file to open first
- `build.rs`: compiles `teammates/`, `skills/` and `workflows/` into the crate
- The child docs own `src/taskledger/`, `src/harness/`, `src/workspace/`, `src/messaging/`, `src/telemetry/` and `tests/`
- This doc owns the other modules: `ids`, `clock`, `fsx`, `procid`, `exeid`, `heartbeat`, `hosttools`, `sweep`, `runtime`, `roster`, `hooks`, `prompts`, `skills`, `skill_graph`, `langrules`, `routing`, `execution`, `project_notes`, `review`, `compaction`, `browser`, `usage`, `vcs`, `workflows`, `digest`, `yaml`, `random`, `testkit`

## Local Contracts

Tests in `tests/arch_scan.rs` and `tests/architecture_doc.rs` enforce these rules:

| rule | test | do this instead |
|---|---|---|
| No `std::env` read outside `src/runtime/` | `arc_05_no_ambient_env_in_core` | Read the value in `runtime/` into `RuntimeContext` and pass it down |
| No `set_var(` or `remove_var(` | `arc_06_env_mutation_sites_reduced` | Put the variable on the child `Command` |
| No branch on the text of an error message | `arc_22_no_error_string_matching` | Match a typed error with `downcast_ref` |
| Outside tests, `HarnessKind` variants are matched only under `harness/`, in `roster/validation.rs` and under `roster/validation/` | `arc_10_harness_match_only_in_harness` | Add a field to `Capabilities` in `harness/capabilities.rs` and read it |
| No file that only re-exports | `arc_25_no_shim_modules` | Import an item from the module that owns it |
| `env_remove` of the API key appears only in `runtime/` and `harness/launch.rs` | `arc_88_children_are_scrubbed_in_one_place` | Call `runtime::process::scrub_child_env` |
| Every `FORBIDDEN_ENV` list names the same keys as the one in `harness/launch.rs` | `mut_10_every_forbidden_env_list_names_the_same_keys` | Change every list in the same change |
| Only the code listed in `SKIPPED_TEXT_READERS` reads with serde a `Teammate`, a `Base` or a type that holds one | `mut_15_only_listed_code_reads_a_teammate_or_a_base_with_serde` | Add the reader to the list, with how it gets the skipped text (`persona`, `body`) back |
| `prompts.rs` names no `HarnessKind`, `BalanceMode`, `ExecutionStatus` or `routing::` | `arc_10_prompts_hold_no_execution_policy` | Keep execution policy out of briefing rendering |
| `skills.rs` and `skills/` name no harness flag | `skl_05_core_skill_model_has_no_harness_flags` | Put the flag in the harness adapter |
| `compaction/window.rs` and `compaction/policy.rs` do no I/O | `ctx_07_compaction_pure_modules_do_no_io` | Do the I/O in `compaction/job.rs` or the caller |
| Every `pub mod` in `src/lib.rs` has a row in `docs/architecture.md` | `every_core_module_has_a_row_in_the_architecture_doc` | Add the row in the same change |
| No type named plain `Ledger` | `no_core_type_is_named_plain_ledger` | Name the store, for example `taskledger::store::Store` |

Decisions that hold across modules:

- Read the time only through `clock` ([ADR 0073](../../docs/adr/0073-horch-reads-the-time-from-one-pinnable-clock.md)). `HORCH_NOW` pins it
- Do durable and bounded file I/O through `fsx` ([ADR 0072](../../docs/adr/0072-durable-and-bounded-file-io-goes-through-fsx.md)). A cross-process lock is a directory ([ADR 0070](../../docs/adr/0070-cross-process-locks-are-directories-published-with-their-owner.md))
- Before a write, a stop or a removal, only a missing file counts as absent. `fsx::read_text_if_present` returns each other read error. Keep the old state, or move a damaged file aside, and name the file 1 time with `fsx::warn_once_per_file` and what the operator can do
- Name a process by its pid and start time, and stop a worker only by that recorded identity ([ADR 0050](../../docs/adr/0050-a-process-is-named-by-its-pid-and-start-time.md), [ADR 0002](../../docs/adr/0002-stop-workers-only-by-recorded-pid.md))
- Every child process gets a scrubbed environment, and none receives `ANTHROPIC_API_KEY` ([ADR 0064](../../docs/adr/0064-child-processes-get-a-scrubbed-environment.md), [ADR 0008](../../docs/adr/0008-no-child-process-receives-anthropic-api-key.md))
- Start a child that no caller waits for with `runtime::process::spawn_unattended`. A dropped `Child` stays defunct until its parent ends ([ADR 0251](../../docs/adr/0251-a-detached-child-starts-a-new-session-and-a-thread-reaps-it-when-no-caller-waits.md))
- Identifiers are typed values from `ids` ([ADR 0074](../../docs/adr/0074-identifiers-are-typed-values-with-fixed-formats.md))
- The sweep removes state only when its owner is provably gone ([ADR 0079](../../docs/adr/0079-the-sweep-removes-state-only-when-its-owner-is-provably-gone.md))
- Every command that starts an agent CLI, `git` over the network or a probe runs without the `FORBIDDEN_ENV` keys, also outside a launch: session discovery, the updater, a quota probe, a host tool check (`hosttools.rs` `probe`), `codex queue`, the operator-session summarizer. Each such place has a `mut_09_*` test
- A new field of `Teammate` needs a row in 3 tables, and their tests do not compile without it: `every_field` and the JSON round trip in `src/roster/teammate.rs`, and the owner table of `merge` in `src/routing/decision.rs`. `persona` is the only field that serde skips
- Session records stay byte-compatible with older horch versions ([ADR 0048](../../docs/adr/0048-session-records-stay-byte-compatible-with-older-horch-versions.md))
- A skill bundle closes only over skill links that set `class: gating` explicitly and are not `conflicts_with` (`skills/resolution.rs` `close_over_gating`, [ADR 0224](../../docs/adr/0224-skill-bundles-close-over-explicit-gating-edges.md))
- A compaction handoff file lives under `<state root>/handoffs/<workspace>/` (`compaction/policy.rs` `handoff_path`). A pane gets its path in `HORCH_HANDOFF` ([ADR 0223](../../docs/adr/0223-compaction-handoffs-live-under-the-state-root.md))

`langrules` holds the language rules (the stores, the selection, the mirror, the evidence and the verdicts; [ADR 0242](../../docs/adr/0242-claude-reads-language-rules-from-a-mirror-in-the-project-and-every-other-harness-gets-them-as-text.md), [ADR 0243](../../docs/adr/0243-a-language-rule-keeps-its-evidence-and-a-retro-archives-it-to-test-that-it-is-still-needed.md)). Its contracts:

- It reads no environment and no clock. A caller passes the paths, `today` and `at`
- `evaluate` is pure: it does no I/O, and every row of its verdict table has a unit test
- A file `evidence/<id>.jsonl` is append-only, and only `horch rules` commands write it. A launch writes into no store
- A delivery error is a `NOTE` line and never fails a launch or a claim
- No `pub` item lands without a caller outside its own tests ([ADR 0198](../../docs/adr/0198-dead-code-the-compiler-cannot-see-fails-a-text-check.md))

`scripts/check-deps.sh` (`allowed_core`) lists the only direct dependencies this crate may have.

## Work Guidance

- Before you change a module, read its section of `docs/adr/README.md`. The records are grouped by subsystem
- To add a teammate, a skill, a harness or a workflow, follow `docs/recipes/add-teammate.md`, `add-skill.md`, `add-harness.md` or `add-workflow.md`
- The roster rules that `horch teammates --check` applies are in `src/roster/validation.rs`: `check`, `check_teammate` and the rules of 1 teammate. `src/roster/validation/` has 1 file per rule family: `context.rs` (compaction and context windows), `defaults.rs` (harness defaults), `fallback.rs` (fallbacks), `hooks.rs` (the key `hooks`) and `skills.rs` (skill links, categories, coverage). The tests of a family are in `<family>/tests.rs`. The rules include the coverage rule: a bundled skill that no built-in teammate links fails
- `src/execution/lifecycle.rs` holds the worker process: `WorkerSteps`, `run_worker` and `PaneWorker`. `src/execution/lifecycle/` has 1 file per other subject: `done.rs` (`horch done`), `startup.rs` (startup errors and the wait of `horch spawn`) and `parent_servers.rs` (the report and broker servers of the parent). `lifecycle.rs` re-exports their public items
- `src/routing/runs_on.rs` is the 1 answer to what a teammate can run on (`options`), to a choice of a ticket (`choose`) and to what falls away on another harness. A caller passes the `Computer`; read it with `Computer::read` outside a write transaction, because it starts `codex debug models` ([ADR 0312](../../docs/adr/0312-a-ticket-says-what-its-teammates-run-on.md))
- `skill_graph` reads a `SkillCatalog` and a `Roster`, and it does no routing. Only `skill_graph/loader.rs` reads files. It owns the `graph/logic.yaml` schema, the links built from `plan_activation` and `skill_links`, the validator (it also runs `workflows::validate::check` on the workflow that has the id of a skill), the gap report, `horch skills search` ranking and the step map and trigger list renderers. To change a graph, follow `docs/recipes/add-skill-graph.md`
- `skill_graph::Inputs::load` is the 1 way to build graph inputs. Runtime callers pass the roster and the catalog that horch loads on the machine, so user teammates and operator skills are in the graph. Each node and gap row records its origin, `builtin` or `user`. The repository completeness test and the CI coverage gate stay on `Roster::builtin` and `SkillCatalog::bundled`
- `src/roster/hooks.rs` holds the key `hooks`: `HookMap` parses 1 level and refuses a bad entry, and `merge` joins the levels. `Teammate.hooks` and `Base.hooks` each hold only their own level, because a phase must be able to skip a hook of the base. Call `Roster::merged_hooks` for the 2 together. `src/workflows/validate/hooks.rs` checks the key in a workflow and in a phase (rule V20) with the functions of `src/roster/validation/hooks.rs`. It also refuses a `turn_end` hook when a teammate of the phase has none, because the launch installs that event only from the base and the teammate
- `workflows/` is the only source of a built-in workflow ([ADR 0227](../../docs/adr/0227-workflows-live-as-yaml-and-guides-in-workflows.md)). `build.rs` compiles it in, and `WorkflowCatalog` reads the compiled copy or the folder of `--dir`. The structs of `src/workflows/schema.rs` are the only schema, with `deny_unknown_fields`. `src/workflows/validate.rs` holds the rules V1 to V20, and `plan.rs` writes `MAP.md` and the tickets that `add-map` queues. A skill file never declares a workflow
- A named workflow is a graph file of the operator in `<data root>/workflows/` ([ADR 0292](../../docs/adr/0292-a-named-workflow-is-a-graph-file-of-the-operator.md)). `workflows/graph.rs` is its only schema, `Graph::compile` makes the `Workflow` in memory, and only `workflows/named.rs` writes the folder. It has no hooks and no final steps, except as a copy
- A node of a graph file is a step, a step of the orchestrator or a team ([ADR 0305](../../docs/adr/0305-a-workflow-file-holds-the-model-choice-orchestrator-steps-and-teams.md)). `graph/keys.rs` holds the shapes, `graph/team.rs` makes the phases, and `workflows/work.rs` gives their ticket fields to the checks of the ledger. Never write a second check of a model choice or a team there. `graph/approvals.rs` is the only place that reads or drops an approval
- A copy of a built-in workflow holds only names: `fork_of` and the `phase` of a node ([ADR 0311](../../docs/adr/0311-a-copy-of-a-workflow-names-the-phases-of-its-original.md)). `workflows/graph/copy.rs` takes the rules, checks, gates, loops and hooks from the binary. Never add a key to `graph.rs` that holds a command, because a shared file could then bring one. A copy can lose an approval, but never in silence: `graph/copy/waits.rs` names it as a hint. The page and the commands use `workflows/library.rs`. A save refuses a file over `MAX_FILE_BYTES`, so that each saved file can be read and imported
- `horch ledger claim` finds the levels workflow and phase through `tasks.phase` (`<workflow id>/<phase id>`) in the workflows of the binary, and for a copy in its original (`src/hooks/task_levels.rs`). A final step has a phase id that the YAML does not have, so it gets only the level of the workflow
- `src/hooks/` runs the hooks ([ADR 0284](../../docs/adr/0284-one-hook-runner-with-thin-harness-adapters.md)). A built-in has 1 file and 1 row in `builtin.rs`, and an adapter has 1 file and 1 row in `adapter/mod.rs`. A broken hook never blocks, and each message starts with `hook <id>: `. An adapter that gets a tool with an unknown name sets `HookInput::unknown_tool`: the hooks still run, and the run is recorded as `unknown-tool:<name>` with `error`. A worker with no `spec.json` gets the hooks of the roster of today, and no hook when the roster has no such teammate. Write a tool command or a path of the hook input to no log. A built-in reads git only through `hooks/branch.rs`, and it starts no program that a project file names: `rust_format.rs` reads the toolchain file itself and passes only a channel name to rustup. A built-in starts a program on the files of a worker through `Host::sandboxed`, which uses the check of the pane when the parent of a sandboxed Claude pane runs the hook. A built-in gets a deadline, and each program that it starts ends at it. `hooks.yaml` names a task by its `task_id`, because each run has a `T-1`. A message names a command that changes a file only when the blob in the branch is the one from before the landed work
- A new field of `Teammate`, such as `skill_links`, also needs a line in `teammates/_template.md`. The task ledger table `skill_steps` (written by `horch ledger step`) belongs to `src/taskledger/`; `horch ledger finish` never reads it ([ADR 0263](../../docs/adr/0263-step-maps-are-delivered-and-measured-before-any-finish-gate-exists.md))

## Verification

- `cargo test -p horch-core --test arch_scan` and `cargo test -p horch-core --test all architecture_doc::`
- `cargo test -p horch-core --test all <file>::` for the module you changed
- `scripts/check-deps.sh` after a change to `Cargo.toml`

## Child KEYS Index

- [src/taskledger/AGENTS.md](src/taskledger/AGENTS.md) — The SQLite task ledger: runs, tasks, claims, the watchdog, the finish steps and worktree triage.
- [src/harness/AGENTS.md](src/harness/AGENTS.md) — One adapter per agent CLI, its capabilities and the launch flow.
- [src/workspace/AGENTS.md](src/workspace/AGENTS.md) — The `PaneHost` handle over herdr and hc, placement, layout and tiling.
- [src/messaging/AGENTS.md](src/messaging/AGENTS.md) — The worker brief, the mailbox, durable mail and message delivery.
- [src/telemetry/AGENTS.md](src/telemetry/AGENTS.md) — Per-pane token telemetry, the collector, the invocation log and the queries.
- [tests/AGENTS.md](tests/AGENTS.md) — Integration tests, architecture scans, oracles, goldens and fixtures.
