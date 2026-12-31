# Architecture: what lives where

This page tells you what the program does and which file to open for each
concern. For how the commands connect at run time, see
[command-flow.md](command-flow.md).

## 1 program over 1 core

| binary | entry file | what it does |
|---|---|---|
| `horch` | `crates/horch/src/main.rs` | Runs a fleet: 1 orchestrator pane that spawns worker panes, the task ledger, messaging, tiling, cost and telemetry |

The binary is thin. It parses flags, builds a `RuntimeContext`, calls
`horch-core`, and prints the result. Every worker starts through the spawn
service, and its session record goes to the `session_records` table of the
task ledger.

The workspace has 7 crates:

| crate | holds |
|---|---|
| `crates/horch-core` | The domain: roster, harnesses, routing, executions, messaging, workspace, telemetry, the task ledger |
| `crates/horch` | The `horch` CLI |
| `crates/horch-marketplace` | Skill sources, installs and the lockfile |
| `crates/horch-e2e` | Fake harness binaries and the hermetic end-to-end tests |
| `crates/herdr-install` | The Herdr CLI installer |
| `crates/herdr-docs-sync` | The mirror of the herdr, herdr-core and herdr-app docs into `herdr-docs/` |
| `crates/ui-prop-tester` | A second tool binary: property testing for web and terminal UIs |

## The rules the tests enforce

`crates/horch-core/tests/arch_scan.rs` scans the source. A junior can break
these rules by accident:

| test | rule | what to do instead |
|---|---|---|
| `arc_05_no_ambient_env_in_core` | No `std::env` read in `horch-core` outside `runtime/` | Read the value in `runtime/` into `RuntimeContext` (`crates/horch/src/bootstrap.rs` builds it once) and pass it down |
| `arc_06_env_mutation_sites_reduced` | No `set_var(` or `remove_var(` in `horch-core` or `horch` | Put the variable on the child `Command` |
| `arc_22_no_error_string_matching` | No branch on an error's message text | Match a typed error (`downcast_ref`); pick an exit code from `crates/horch/src/exit.rs` by type |
| `arc_10_harness_match_only_in_harness` | Outside tests, `HarnessKind` variants are matched only under `harness/`, in `roster/validation.rs` and under `roster/validation/` | Add a field to `Capabilities` in `harness/capabilities.rs` and read it |
| `arc_25_no_shim_modules` | No file that only re-exports; each `pub use` names one of the file's own child modules | Import an item from the module that owns it; make an item `pub(crate)` when nothing outside the crate uses it |

## horch-core modules

`crates/horch-core/src/lib.rs` lists the modules. "Start at" is the file to
open first.

| module | owns | start at |
|---|---|---|
| `ids` | typed identities (`ExecutionId`, `RoleName`, `PaneId`, ...) | `crates/horch-core/src/ids.rs` |
| `random` | 16 random bytes from the operating system | `crates/horch-core/src/random.rs` |
| `clock` | the one clock horch reads (`HORCH_NOW` pins it) | `crates/horch-core/src/clock.rs` |
| `fsx` | durable file writes and the cross-process directory lock (`DirLock`) | `crates/horch-core/src/fsx.rs` |
| `procid` | process identity: a pid with its start time, and the signal to that exact process | `crates/horch-core/src/procid.rs` |
| `exeid` | which binary a long-lived horch process runs, so a stale watchdog or collector is noticed after an install | `crates/horch-core/src/exeid.rs` |
| `heartbeat` | the liveness of background jobs (the compaction job) | `crates/horch-core/src/heartbeat.rs` |
| `hosttools` | the host tools that a teammate or a project needs (Xcode, Blender, Godot, Rust, git-lfs, Docker, Node, Antigravity): `HostTools::report` gives the notes and warnings of `horch doctor` | `crates/horch-core/src/hosttools.rs` |
| `sweep` | the removal of stale state whose owner is gone (records, spools, sockets, registries, mail, bundles, codex homes, temp files), run by `fleet`, `spawn` and `doctor --clean` | `crates/horch-core/src/sweep.rs` |
| `runtime` | the process boundary: `RuntimeContext`, backend resolution (`herdr` vs `hc`), paths, binary overrides (`HORCH_*_BIN`), fault points | `crates/horch-core/src/runtime/context.rs`, `crates/horch-core/src/runtime/backend.rs`, `crates/horch-core/src/runtime/paths.rs`, `crates/horch-core/src/runtime/bins.rs` |
| `roster` | `teammates/` files: parsing, layering, `--check` rules, effort and permission mapping | `crates/horch-core/src/roster/repository.rs`, `crates/horch-core/src/roster/validation.rs` (rule families in `crates/horch-core/src/roster/validation/`) |
| `prompts` | rendering briefings from `teammates/` | `crates/horch-core/src/prompts.rs` |
| `skills` | skill catalogs, phase selection, activation plans, launch bundles | `crates/horch-core/src/skills/selection.rs`, `crates/horch-core/src/skills/catalog.rs` |
| `skill_graph` | the skill graph: the `graph/logic.yaml` schema of a skill, teammate-to-skill links from the activation plan and `skill_links`, the validator (`horch skills graph check`), the ranked gap report (`horch skills graph gaps`) and search (`horch skills search`, `horch teammates search`). `search/` holds 1 unit per rule: tokenizing and word folding, the BM25 index, scoring, graph propagation, teammates and eligibility, the `LOAD FIRST` confident match, the findability check (`horch skills graph check`, `not_findable` gaps) and the synonym file `synonyms.yaml`; `params.rs` names every weight | `crates/horch-core/src/skill_graph/mod.rs`, `crates/horch-core/src/skill_graph/validate.rs`, `crates/horch-core/src/skill_graph/search/mod.rs`, `crates/horch-core/src/skill_graph/search/params.rs` |
| `langrules` | language rules: the user store `<home>/.config/horch/rules/` and the project store `<project root>/.fleet/rules/` (`store.rs`, `rule.rs`: the rule file format with its version key, the settings of `config.yaml`), the `**/` globs (`glob.rs`), the selection for a scope and the text of the prompt channel (`select.rs`, `deliver.rs`), the Claude mirror in `.claude/rules/horch/` (`mirror.rs`), the evidence of each rule and the injection log (`evidence.rs`, `injections.rs`), the pure verdict of a retro (`evaluate.rs`, `candidates.rs`) and the proposals from lessons (`lessons.rs`) (`horch rules`) | `crates/horch-core/src/langrules/store.rs`, `crates/horch-core/src/langrules/select.rs`, `crates/horch-core/src/langrules/deliver.rs`, `crates/horch-core/src/langrules/mirror.rs`, `crates/horch-core/src/langrules/evidence.rs`, `crates/horch-core/src/langrules/evaluate.rs` |
| `harness` | 1 adapter per agent CLI (claude, codex, OpenCode, pi, Prime, Antigravity), capabilities, the launch flow, the `agent-list` inventory; the journal hook entries and their opt-in install, remove and status (`hooks`) | `crates/horch-core/src/harness/mod.rs`, `crates/horch-core/src/harness/launch.rs` |
| `hooks` | the hook runner: `run_event` merges the 4 levels, applies the off switch and runs each hook with a time limit (`command.rs` a `run` hook, `builtin.rs` the table of the built-ins, 1 file for each). `spec.rs` holds `spec.json` and `task.json`, `task_levels.rs` finds the hooks of a workflow and a phase at the claim, `switch.rs` `hooks.yaml`, and `adapter/` 1 translator for each harness with native hooks | `crates/horch-core/src/hooks/mod.rs`, `crates/horch-core/src/hooks/spec.rs`, `crates/horch-core/src/hooks/builtin.rs`, `crates/horch-core/src/hooks/adapter/mod.rs` |
| `routing` | quota-aware routing: policy, quota pools, the spawn decision, manual overrides and their merge (`merge_overrides`), the quota history, what a teammate can run on and what it loses there (`runs_on.rs`) | `crates/horch-core/src/routing/decision.rs`, `crates/horch-core/src/routing/runs_on.rs`, `crates/horch-core/src/routing/quota.rs`, `crates/horch-core/src/routing/quota_override.rs`, `crates/horch-core/src/routing/snapshot.rs` |
| `execution` | executions: model, the session record (`horch sessions`) and its store in the `session_records` table, spawn plan, the spawn service, lifecycle (`done`) | `crates/horch-core/src/execution/service.rs`, `crates/horch-core/src/execution/store.rs` |
| `messaging` | the worker brief, the mailbox, and the send path of a message (`post`: `send`, `answer`, `queue`) | `crates/horch-core/src/messaging/post.rs`, `crates/horch-core/src/messaging/brief.rs`, `crates/horch-core/src/messaging/mailbox.rs` |
| `project_notes` | durable project facts (`horch note --fact`) and the host line of every brief | `crates/horch-core/src/project_notes.rs` |
| `review` | the operator review: the notes file, the blob hash, the slug, target and round resolver, the walkthrough sidecar, and the store of drafts and question threads | `crates/horch-core/src/review/notes.rs`, `crates/horch-core/src/review/walk.rs`, `crates/horch-core/src/review/store.rs` |
| `taskledger` | the SQLite task ledger (`horch ledger`): runs, tasks, claims, workers, the watchdog, the finish steps, deterministic stop, the import of old JSON ledgers, the worktree triage of parked worktrees (`taskledger/triage/`), the gates with a default answer (`gates.rs`, table `task_gates`), the review loops (`loops.rs`, table `task_loops`) and the fan-out expansion (`tasks/expand.rs`) | `crates/horch-core/src/taskledger/mod.rs`, `crates/horch-core/src/taskledger/finish/mod.rs` |
| `compaction` | context windows, thresholds, row states and the compaction job | `crates/horch-core/src/compaction/policy.rs`, `crates/horch-core/src/compaction/job.rs` |
| `browser` | the shared headless `chrome-headless-shell` of each fleet: `<state root>/browser/`, `<data root>/browser-bin/`, the `BrowserRuntime` seam, binary install, start and verification, status | `crates/horch-core/src/browser/install.rs`, `crates/horch-core/src/browser/endpoint.rs`, `crates/horch-core/src/browser/mod.rs` |
| `workspace` | the `PaneHost` handle (`herdr` and `hc` + `herdr-app` clients), bounded CLI command runner, spawn placement, layout, tiling and balancing | `crates/horch-core/src/workspace/host.rs`, `crates/horch-core/src/workspace/herdr.rs`, `crates/horch-core/src/workspace/hc.rs`, `crates/horch-core/src/workspace/exec.rs`, `crates/horch-core/src/workspace/place.rs`, `crates/horch-core/src/workspace/tile.rs` |
| `yaml` | the YAML values of a file that horch writes back (a rule file, `hooks.yaml`): the key order, the tags and the numbers stay. Every YAML text is read by `horch_marketplace::yaml::from_str`, which sets the limits for aliases and depth | `crates/horch-core/src/yaml.rs` |
| `telemetry` | live per-pane token telemetry and the collector; the invocation log (`invocations`); the hook run log (`hook_runs`); the hook event log (`hooks`); the daily work journal, its disk loader and its summary store (`journal`, `journal/`); the background summarizer of ended operator sessions (`summarize`); the pure queries the web page reads (`query`, `query/`) | `crates/horch-core/src/telemetry/collect.rs`, `crates/horch-core/src/telemetry/readers.rs`, `crates/horch-core/src/telemetry/invocations.rs`, `crates/horch-core/src/telemetry/hook_runs.rs`, `crates/horch-core/src/telemetry/query.rs` |
| `usage` | what a run cost, read back from each harness's own records | `crates/horch-core/src/usage.rs` |
| `vcs` | typed git and landing | `crates/horch-core/src/vcs/git.rs` |
| `workflows` | the `workflows/` files that `build.rs` compiles in: the schema (`schema.rs`), the catalog (`catalog.rs`), the validator of rules V1 to V20 (`validate.rs`), the planner (`plan.rs`), the answers of the operator and the `when` condition of a phase (`answers.rs`, `when.rs`) and the programs of the toolchain (`toolchain.rs`). `graph.rs` is the graph file of a named workflow, with its compile to a `Workflow`, its copy of a built-in workflow (`copy.rs`, and `copy/waits.rs` for the approvals and reviews that a changed link takes away) and its hints in `graph/`, and `named.rs` is the store of these files. `share.rs` reads a file of another person, and `library.rs` is the 1 place where the commands and the page read, copy, export, import and save a workflow | `crates/horch-core/src/workflows/schema.rs`, `crates/horch-core/src/workflows/catalog.rs`, `crates/horch-core/src/workflows/validate.rs`, `crates/horch-core/src/workflows/plan.rs` |
| `digest` | sha256 digests | `crates/horch-core/src/digest.rs` |

The harness kinds are in `harness/mod.rs` (`HarnessKind`): `claude`, `codex`,
`opencode`, `pi`, `prime`, `antigravity`, and `none` (the smoke fake). Each
real kind has one adapter file in `harness/` and one `Capabilities` constant
in `harness/capabilities.rs`.

## The CLI layer

`crates/horch/src/cmd/` holds 1 file per `horch` command group:

| file | command |
|---|---|
| `agentlist.rs` | `horch agent-list` |
| `analyser.rs` | the complexity analyser of a release: `horch install` unpacks `complexity-sweep.tar.gz` (`.zip` on Windows) next to `horch`, and the complexity-sweep step looks there first |
| `balancecmd.rs` | `horch balance` |
| `browser.rs` | `horch browser binary`, `endpoint`, `status`, `stop` (the shared headless Chrome of each fleet) |
| `channel.rs` | `horch channel serve` (hidden; the worker-report channel relay, an MCP stdio server) |
| `compact.rs` | `horch compact` |
| `context.rs` | `horch context` |
| `cost.rs` | `horch cost` |
| `cost/` | the report tables and rendering of `horch cost` |
| `delivery_probe.rs` | the delivery checks of `horch fleet` and `horch doctor` |
| `doctor.rs` | `horch doctor` |
| `hook.rs` | `horch hook record` (a harness hook appends 1 hook event for the journal, writes the no-op stdout of the harness and always exits `0` within 500 ms) |
| `hookcmd.rs` | `horch hook run` (the native hook command of a pane), `list`, `off` and `on` |
| `install.rs` | `horch install` (keeps the build in its version folder, copies `horch` to the bin folder unless that would lock a running fleet out of the task ledger, and deletes a retired `multi-herdr-dataset`) |
| `hooks.rs` | `horch hooks install`, `remove` and `status` (opt-in horch hooks in the operator's own Claude, Codex, Antigravity and pi settings; `install` takes each detected harness or `--harness <h>`; an unedited file gets its exact old bytes back on `remove`) |
| `journal.rs` | `horch journal` (prints 1 local day as Markdown or `--json`, read from disk with no collector; `--watch` prints it again every 5 s; writes no file) |
| `layoutcmd.rs` | `horch layout` |
| `sessionscmd.rs` | `horch sessions`, `horch ledger legacy` (the old session-ledger plumbing) |
| `mail.rs` | `horch mail courier` (hidden; delivers durable worker mail) |
| `marketplacecmd.rs` | `horch marketplace` |
| `messaging.rs` | `horch tell`, `inbox`, `peek`, `note`, and `done` in `messaging/done.rs` |
| `mod.rs` | the module list and `load_roster` |
| `mode.rs` | `horch mode` (switches a Codex pane between write and plan) |
| `quotacmd.rs` | `horch quota`, `quota set`, `quota clear` |
| `recipes.rs` | `horch fleet`, `horch orchestration`, `horch pane-launch` (hidden) |
| `recipes/start_view.rs` | Fleet start summary, session picker and confirmation prompts |
| `restore.rs` | herdr's agent session restore: the restored pane's identity, and the warning in `fleet` and `doctor` |
| `review/` | `horch review`, `review check`, `review answer`; `server.rs` serves the local review page on `127.0.0.1` (routes, the Host, Origin and token checks, drafts, questions, submit), `assets.rs` embeds `crates/horch/review-ui/` |
| `route.rs` | `horch route` |
| `rulescmd.rs` | `horch rules`: `list`, `show`, `check`, `match`, `brief`, `add`, `edit`, `archive`, `restore`, `remove`, `sync`, `import-lessons`, `pending`, `approve`, `decline` and `evaluate` over the language rule stores. The command gathers facts (files, diffs, the run) and `langrules` decides |
| `selfupdate.rs` | `horch self-update`, the stale-version warning at boot, and the restart of a fleet start on the kept copy of its build |
| `skillscmd.rs` | `horch skills` |
| `smoke.rs` | `horch smoke messaging`, `fleet`, `tile` |
| `spawn.rs` | `horch spawn` |
| `taskledger/` | `horch ledger` (the SQLite task ledger): every subcommand except `legacy`. `mod.rs` holds the subcommand list and the dispatch, `run_cmd.rs` the runs, `queue_cmd.rs` the changes to the queue, `map_cmd.rs` `add-map` and its dry run, `group_cmd.rs` `task-own`, `group` and the shared-worktree part of the claim, `gate_cmd.rs` the operator gates with a default answer, `claim_cmd.rs` the claim and the progress reports, `debug_cmd.rs` the error reports of a worker, `finish_cmd.rs` worktrees, finish, done and stop, `read_cmd.rs` the reads and the import, `autospawn_cmd.rs` the pause of automatic spawning |
| `taskledger_broker.rs` | `horch ledger commit`, `rebase-continue`, `rebase-abort`, and `worktree new` and `drop` in a pane with a git broker, and the request that has the parent of such a pane run a `horch` command |
| `taskledger_claim.rs` | which orchestrator owns a run: the claim at a launch, `horch ledger run claim`, the claim by a command that changes a run, `horch ledger run notices` and the status line |
| `taskledger_complexity.rs` | `horch ledger complexity`: every complexity-sweep finding of the change before finish, or of this worktree against main without a claimed task |
| `taskledger_facts.rs` | `horch ledger facts`: the read-only run board. Text starts with the Check-in headline line; `--json` prints the same bytes as `GET /api/runs/<slug>/board` (or `/tasks/T-<n>` with `--task`); `--work` prints the time and the work counts of 1 board query; `--records` prints the recorded run facts of `taskledger::facts` instead of the board |
| `taskledger_finish.rs` | `horch ledger finish`: the finish steps in the foreground or detached, and the mail with the result of a detached finish |
| `taskledger_spawn.rs` | the task-ledger side of `horch spawn`: the worker row and its id in the brief |
| `taskledger_wake.rs` | the wake lines the task ledger sends the orchestrator |
| `taskledger_watch.rs` | `horch ledger watch` (the watchdog) and its restart when it goes quiet |
| `teammatescmd.rs` | `horch teammates` |
| `telemetry/` | `horch telemetry`, `ensure`, `url`, `open`, `collect`; `collector.rs` runs the ticks and the shared state, `server.rs` and `server/` the HTTP/1.1 server on `127.0.0.1` (`server/http.rs` the request parser and 1 thread per connection; routes, security checks, SSE, writes, embedded assets) |
| `tilecmd.rs` | `horch tile` |
| `update.rs` | `horch update`, and the update step of `fleet` and `orchestration` |
| `usagecmd.rs` | `horch usage` |
| `versions.rs` | the folder of each installed build under `<data root>/versions/`: its name, the kept copy of the running build, the bin folder it was installed to, and the removal of unused folders |
| `worker.rs` | `horch worker` (hidden; runs inside a spawned pane) |
| `workflow.rs` | `horch workflow list`, `search`, `show`, `check` and `plan` over the workflows of `workflows/` and the named workflows of the operator, or over the ones of `--dir`. The command gathers facts and `horch_core::workflows` decides |
| `workflow_share.rs` | `horch workflow fork`, `export`, `import` and `save` over `horch_core::workflows::library` |
| `worktree.rs` | `horch worktree new`, `land`, `list` (outside a ledger run); `horch worktree triage`, `triage apply`, `restore` and `horch ledger gc` (#308) |

Shared files: `crates/horch/src/bootstrap.rs` (the one read of the process
environment), `crates/horch/src/exit.rs` (exit codes), `crates/horch/src/output.rs`
(stdout without a panic on a closed pipe).

`crates/horch/ui/` holds the telemetry web page: plain ES modules and CSS,
with no build step. `cmd/telemetry/server/assets.rs` embeds them into the
binary with `include_bytes!`. `crates/horch/review-ui/` holds the review page
of `horch review` the same way, embedded by `cmd/review/assets.rs`.

## Where state lives

| what | path | source |
|---|---|---|
| state root | `$HORCH_STATE_DIR`, else `${XDG_STATE_HOME:-~/.local/state}/horch` | `runtime/paths.rs` `state_root` |
| session records | the `session_records` table of the task ledger (`<state root>/ledger.sqlite3` when `HORCH_STATE_DIR` is set); an old `<state root>/<slug of the project path>.json` is read only, and a record that only it has is not resumed | `execution/store.rs` `ExecutionStore::for_project` |
| task ledger | `$HORCH_LEDGER_DB`, else `~/.horch/ledger.sqlite3`, 1 file per machine | `taskledger/store.rs` `default_path` |
| review drafts, question threads and the sent notes | `<state root>/review/<repo key>/<slug>-<target>/` (`draft.json`, `thread.json`, `sent.json`) | `review/store.rs` `repo_dir` |
| compaction handoffs | `<state root>/handoffs/<workspace>/<role>-whats-next.md` (`$HORCH_HANDOFF` in the pane) | `compaction/policy.rs` `handoff_path` |
| skill bundles per launch | `<state root>/skill-bundles/<execution id>/` | `skills.rs`, `harness/launch.rs` |
| hooks of 1 pane | `<data root>/hooks/<record id>/` (`spec.json` from the launch, `task.json` from the claim) | `hooks/spec.rs` |
| hook off switch | `~/.config/horch/hooks.yaml` | `hooks/switch.rs` |
| telemetry: collector lock, snapshot, server address, invocation log, hook run log, quota history, manual overrides | `<state root>/telemetry/` (`server.json`, `invocations-YYYY-MM.jsonl`, `hook-runs-YYYY-MM.jsonl`, `quota-history-YYYY-MM.jsonl`, `quota-overrides.json`) | `telemetry/mod.rs` `dir`, `telemetry/invocations.rs`, `telemetry/hook_runs.rs`, `routing/snapshot.rs` |
| socket that gives `horch telemetry open` a key for the telemetry page, closed to each sandboxed pane (no file holds the token) | `<state root>-broker/page-key.sock` | `crates/horch/src/cmd/telemetry/server/key_socket.rs` |
| hook events (prompt previews stay here, never in the token or quota files) | `<state root>/telemetry/hooks-YYYY-MM.jsonl` (UTC month, mode `0600`, kept 400 days) | `telemetry/hooks.rs` |
| operator-session summaries (1 line each, `status` `ok` or `failed`) | `<state root>/telemetry/journal-summaries-YYYY-MM.jsonl` (UTC month of `generated_at`, mode `0600`, kept 400 days) | `telemetry/journal/summaries.rs`, `telemetry/summarize.rs` |
| marketplace skills (data root) | `$HORCH_DATA_DIR`, else `${XDG_DATA_HOME:-~/.local/share}/horch/` | `runtime/paths.rs` `data_root` |
| shared headless Chrome of each fleet | `<state root>/browser/` (layout below) | `browser/mod.rs`, `cmd/browser.rs` |
| `chrome-headless-shell` binary | `<data root>/browser-bin/` | `browser/install.rs` |

`horch ledger legacy path` prints the old JSON session ledger path for the current project.
`horch ledger path` prints the task ledger path.

A herdr pane does not inherit the environment of the `horch` that split it.
So every horch process in a fleet gets the spawner's data root this way:

- The orchestrator pane command sets `HORCH_DATA_DIR` (`cmd/recipes.rs`
  `pane_command_for`, through `PaneShell::command_line_with_env`).
  `pane-launch` and its agent inherit it.
- Every other pane command sets `HORCH_DATA_DIR` the same way (`execution/service.rs`
  `run`, through `PaneShell::command_line_with_env`). The brief carries no
  `data_root` field. `horch worker` and its agent inherit the variable. See
  [command-flow.md](command-flow.md), section 2.

## Shared headless Chrome state

One headless `chrome-headless-shell` serves each fleet. It is never the
operator's Google Chrome. The state lives under `<state root>/browser/`
(`browser/mod.rs`):

| path | what |
|---|---|
| `browser/fleets/<workspace id>/` | the instance of 1 fleet, with the files below |
| `browser/local/` | the instance of a caller with no workspace id, with the files below |
| `browser/exclusive.lock` | machine-wide, held by `horch browser run-exclusive`. Its file `holder` names the worker, the command and the time (`browser/holder.rs`) |
| `browser/exclusive.queue/` | 1 file for each process that waits for `exclusive.lock`, in the order they came ([ADR 0289](adr/0289-the-line-for-the-exclusive-browser-lock-gives-an-order-and-never-the-lock.md)) |

The programs live in the data root, which no sandboxed worker can write
([ADR 0290](adr/0290-programs-that-horch-installs-live-in-the-data-root.md)):

| path | what |
|---|---|
| `<data root>/browser-bin/` | the pinned `chrome-headless-shell`, installed by `horch browser binary` |
| `<data root>/npx/` | the folder that `npx` runs in, for the install and for the MCP servers |

A workspace id becomes a folder name: each character other than a letter,
a digit, `-` or `_` becomes `_`. Each instance folder holds:

| path | what |
|---|---|
| `profile/` | the Chrome user-data folder |
| `start.lock` | serializes the start of Chrome |
| `supervisor.lock` | 1 idle-stop supervisor at a time |
| `state.json` | pid and endpoint of the running Chrome |
| `activity` | the time of the last client use, which the supervisor reads |
| `chrome.log`, `supervisor.log` | output of Chrome and of the supervisor |

`HORCH_STATE_DIR` moves this folder, so tests use their own Chrome. The
state sweep (`sweep.rs`) leaves `browser/` untouched.

The `horch browser` commands (`cmd/browser.rs`) act on the fleet of
`HORCH_WORKSPACE_ID`, or on `browser/local/` without it:

- `binary` prints the path of `chrome-headless-shell`. It resolves
  `HORCH_BROWSER_CHROME`, then `browser-bin/`, then installs the pinned
  version with `npx` (300 s limit) and checks the SHA-256 of its files. It
  exits 1 with 1 line on failure.
- `endpoint` prints the WebSocket URL, and starts the binary when none
  answers. `--chrome` overrides the binary.
- `status` starts nothing. It shows the fleet, health, pages, contexts, idle
  time and the count of fleet Chrome processes with the limit. The JSON output
  includes the family breakdown. `status --all` shows every instance. `status`
  also names each old Chrome of another fleet that has no current supervisor.
- `stop` stops Chrome and its supervisor. It succeeds when Chrome is not
  running. `stop --all` stops every instance.
- `run-exclusive -- <command>` runs a command that starts its own Chrome
  while it holds `exclusive.lock`. After 900 s, or `--limit <seconds>`, it
  ends the command and exits 124. `--hold` keeps the lock until stdin
  closes, and has a limit only with `--limit`. It sets `HORCH_EXCLUSIVE_HELD` in the child. A nested
  `run-exclusive` call sees that variable, prints a message and exits 2.
- `mcp <server>` runs the Playwright or the Chrome DevTools MCP server on
  stdio, attached to the shared Chrome. The tabs and contexts that the server
  opens close when its connection ends. The Chrome DevTools server connects
  through `browser/tether.rs` for this
  ([ADR 0308](adr/0308-a-browser-mcp-server-keeps-no-tab-and-no-context-after-its-connection-ends.md)).

## How teammates and skills get into the binary

`crates/horch-core/build.rs` globs `teammates/` (every file without a leading
`_`, plus `teammates/_base/` and `teammates/_template.md`) and every file
under `skills/`, and compiles them in. Adding a file adds a teammate or a
skill. There is no Rust list to edit. An installed `horch` works without a
checkout.

At run time the roster is layered (`load_roster` in `crates/horch/src/cmd/mod.rs`):

1. the compiled-in files;
2. `~/.config/horch/teammates`;
3. `$HORCH_TEAMMATES_DIR`;
4. an explicit directory. A pane is a fresh shell that does not inherit
   `$HORCH_TEAMMATES_DIR`, so `horch fleet` passes the path to the pane
   outright (`roster/repository.rs` `load_layered`).

A later layer overrides an earlier one for the same teammate name. The `justfile` exports
`HORCH_TEAMMATES_DIR` to the repo's `teammates/`, so `just` recipes always use
your edits.

## Read next

- [command-flow.md](command-flow.md): the commands as diagrams.
- [testing-and-gates.md](testing-and-gates.md): the gate, oracles and fakes.
- The recipes in [README.md](README.md#recipes).
- The spec: [specs/architecture.md](specs/architecture.md).
