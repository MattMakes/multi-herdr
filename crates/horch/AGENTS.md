# horch (the CLI)

## Purpose

The `horch` binary. It parses flags, builds a `RuntimeContext`, calls `horch-core` and prints the result. It also holds the telemetry web server and its page.

## Ownership

- `src/main.rs` (`Cli`, `Command`, the rules that apply to every command, and the tests of all groups), `src/bootstrap.rs` (the one read of the process environment), `src/exit.rs` (exit codes), `src/output.rs` (stdout without a panic on a closed pipe)
- `src/cli/`: the flags and the `dispatch` of each command, 1 file per variant of `Command`: `launch.rs`, `messaging.rs`, `session.rs`, `project.rs`, `measure.rs`, `grid.rs`, `tool.rs`. A new command goes in the file of its group, with its parse tests. `horch --help` lists the commands in the order of the groups, then of the variants (`help_lists_the_same_commands_in_the_same_order` in `src/main.rs`)
- `src/cmd/`: 1 file or folder per command group. `docs/architecture.md` has the table
- `src/cmd/rulescmd.rs`: `horch rules`. The command gathers facts (the stores, the files of a task, the diff of a run) and `langrules` in `horch-core` decides
- `src/cmd/hookcmd.rs`: `horch hook`. A harness starts `hook run` at policy hook events. Native hook commands exit 0, print no mail reminder, start no watchdog and run directly in a report pane (`Command::runs_hooks` in `src/main.rs`)
- Claude and Codex start `hook session-start` to update the pane's session ID and transcript path in the ledger. The command bypasses report dispatch, gives ledger writes a shared 3 s lock wait and exits 0 without output, including when the update fails
- `src/cmd/workflow.rs`: `horch workflow list`, `search`, `show`, `check` and `plan`. The command gathers facts (the files of `--dir`, the named workflows of the operator, the roster, the skills, the old outputs of the repository) and `horch_core::workflows` decides. `src/cmd/workflow_share.rs` has `fork`, `export`, `import` and `save`
- `src/cmd/taskledger/`: `horch ledger`, 1 file per command group (`mod.rs` the list and dispatch, `run_cmd.rs`, `queue_cmd.rs`, `map_cmd.rs`, `group_cmd.rs`, `gate_cmd.rs`, `claim_cmd.rs`, `debug_cmd.rs`, `finish_cmd.rs`, `read_cmd.rs`, `autospawn_cmd.rs`). `src/cmd/taskledger_*.rs` hold `facts`, `claim`, `broker`, `finish`, `spawn`, `wake`, `watch` and `complexity`. The commands `facts` and `auto-spawn status` read a run (`resolve_run`). The commands `auto-spawn pause`, `auto-spawn resume` and `run merge` change a run (`run_to_change`), as `rb_f03_every_ledger_command_says_whether_it_writes_and_claims` lists
- `src/cmd/taskledger/map_cmd.rs`: `add-map` and `add-map --dry-run [--json]`. The dry run opens the ledger read-only (with `--into` it does the expansion in a transaction that it drops), queues nothing, and exits 1 on a format problem and never on god-file evidence. `--json` prints `schema_version`, `map_path`, `problems`, `shortlists` and `report`, and `source` when `--into` reads the run branch. `RunBranchCopy` is the temporary copy of the run branch files that `add-map --into` and `refresh` read ([ADR 0286](../../docs/adr/0286-fan-out-phases-expand-with-add-map-into.md))
- `src/cmd/taskledger/group_cmd.rs`: `task-own add` and `group land`, which only the orchestrator runs and which change a run, and the shared-worktree part of the claim. The rules are in `horch_core::taskledger::group` and `finish::group`
- `src/cmd/telemetry/`: `horch telemetry`, the collector loop and the HTTP/1.1 server on `127.0.0.1` (`server/http.rs`: 1 thread per connection, at most 64 connections, 30 s for each request head and body, a strict parser; the rules are in [ADR 0207](../../docs/adr/0207-the-telemetry-server-serves-each-connection-on-its-own-thread.md))
- `src/cmd/telemetry/server/runs.rs`: the read-only `GET /api/runs` routes of the Run Board. `server/runs_file.rs` serves a file that the run names over `GET /api/runs/<slug>/file`, and refuses transcripts, prompts and pane screens
- `src/cmd/telemetry/server/workflows.rs`: the `/api/workflows`, `/api/workflow-search` and `/api/workflow-parts` routes. It reads and writes workflows only through `horch_core::workflows::library`, as the commands do, so the page and the commands give the same answer. The routes that take a workflow file have their own `BODY_LIMIT`, which comes from `MAX_FILE_BYTES`
- `ui/views/runs/` and `ui/runs.css`: the `Runs` view of the page. `lanes.js` draws the Triage lanes `By worktree` and `By resource` (`lanes=worktree|resource` in the URL, else `default_lanes_mode` of the board). `checkin.js` draws the `G-<group>` badge with the number of workers in the shared worktree. `workflow-graph.js` draws the tab `Workflow` of a run that came from a workflow: it gives the phases to the read-only canvas of `ui/canvas/` and keeps 1 canvas across repaints, so that the zoom and the selection stay. `team-phases.js` joins the phases with the same `node` into 1 team card, and leaves a phase without that key as it is
- `ui/canvas/` and `ui/canvas.css`: the graph canvas (nodes, wires, pan, zoom, gestures, keys). It knows nothing of workflows: a view gives it nodes and wires with `show()` and gets answers through its hooks, so that other views can use it
- `ui/views/workflows.js`, `ui/views/workflows/` and `ui/workflows.css`: the `Workflows` view, which draws, edits and saves named workflows. `store.js` holds the state, the draft in `localStorage` and the save rules, `graph.js` the limits and the cycle check, `links.js` the suggestions of the skill graph, `cards.js` turns a graph into nodes for the canvas, `kinds.js` tells a step, an orchestrator step and a team apart, `runs-on.js` and `runs-panel.js` hold the model choice, `workers.js` reads and writes 1 worker of a node (a step, a member, the lead or the combiner), `team.js`, `team-cards.js` and `team-panels.js` hold a team, `make-team.js` joins steps to a team, `share.js` and `share-panels.js` hold the copy, export and import dialogs. The key `workflow` of the page address and the `alternate` link of `index.html` name the open workflow. The page shows `title`, `goal`, `rule`, `done_when`, `gate`, `review` and `when` of a node only as text and never sends them. The page says `step` to a person where the file and the code say `node`. A card has its own size, and an open team moves its neighbors only in the view. In a graph of more than 20 nodes a card holds only the present teammate, and the selected or focused node gets the other choices, so that an agent can read a page of 60 nodes. The server computes `problems` and `hints`, and the state line shows their number after a save. A view with `unsaved()` and `askToLeave(ctx, go)` can hold a change of view
- `ui/workflow-uses.js`: the list of named workflows on the skill page and in the teammate drawer
- `src/cmd/review/server.rs`: the review page HTTP server on `127.0.0.1`. It reuses `server/http.rs` and `server/security.rs` of the telemetry server, and adds the `X-Horch-Review: 1` header check on every `POST`
- `src/cmd/telemetry/server/security.rs`: the checks of a request, the Content-Security-Policy and the write token of both servers (`PageLock`)
- `src/cmd/telemetry/server/key_socket.rs`: the Unix socket in `<state root>-broker` that gives `horch telemetry open` its link. No file holds the token or a key
- `ui/`: the telemetry web page, in plain ES modules and CSS with no build step
- `review-ui/`: the review page, in plain ES modules and CSS with no build step
- `ui-tests/`: the `node --test` suites of the page's modules, 1 `<module>.test.mjs` per area
- `ui-tests/fixtures/run-board/`: the real JSON of each Run Board route. `crates/horch-core/tests/run_board/ui_fixture.rs` writes it with `HORCH_BLESS=1` and fails when a route sends other JSON. A `Runs` view test renders from it and calls `assertCleanRender` of `ui-tests/runs-real-shape.test.mjs`
- `tests/`: integration tests that run the real binary, and `tests/oracles/` for `horch skills` and `horch sessions` output
- The domain logic belongs to `crates/horch-core`. Keep this crate thin

## Local Contracts

- The binary reads its environment only in `src/bootstrap.rs` ([ADR 0157](../../docs/adr/0157-the-horch-binary-reads-its-environment-only-in-bootstrap.md)). `arc_05_no_ambient_env_in_the_cli` in `crates/horch-core/tests/arch_scan.rs` fails on any other read. Add a field in `crates/horch-core/src/runtime/context.rs` and take it from the context
- No `set_var(` or `remove_var(` in this crate (`arc_06_env_mutation_sites_reduced` in `crates/horch-core/tests/arch_scan.rs`)
- Pick an exit code from `src/exit.rs` by the type of the error, never by its message text
- Bulk output exits quietly on a closed pipe. Print through `src/output.rs` ([ADR 0140](../../docs/adr/0140-bulk-output-exits-quietly-on-a-closed-pipe.md))
- After the `horch fleet` summary, wrap launch messages at 80 columns. Put a path or command on its own line when it does not fit with its label. Keep the whole path or command on that line
- Every entry in `src/cmd/` needs a row in `docs/architecture.md`. `every_cli_file_has_a_row_in_the_architecture_doc` fails without one, and it fails on any other file in that folder
- Every file in `ui/` except `index.html` must be a `.js` or `.css` file in the asset table of `src/cmd/telemetry/server/assets.rs`. `ui_assets_serve_every_file` fails on any other file
- Every file in `review-ui/` except `index.html` must be a `.js` or `.css` file in the asset table of `src/cmd/review/assets.rs`. `rev_ui_assets_serve_every_file` fails on any other file
- Only a command that changes the work of a run starts the watchdog (`Command::starts_a_quiet_watchdog` in `src/main.rs`). A long-lived reader such as the telemetry server never does. A new command goes in 1 of the 2 lists of `only_a_command_that_changes_the_work_of_a_run_starts_a_quiet_watchdog` ([ADR 0236](../../docs/adr/0236-a-ledger-copy-starts-no-watchdog-and-spawns-no-worker.md))
- The telemetry server calls a pane host only in `src/cmd/telemetry/server/agents.rs`: read-only pane lists for `GET /api/agents`, and 1 `agent_focus` per `POST /api/focus` ([ADR 0210](../../docs/adr/0210-the-collector-focuses-a-pane-only-when-the-operator-clicks-jump.md)). No tick moves focus
- No page, no `GET` route, no `server.json` and no output of a command holds the write token of a server. A page gets it from `POST /api/unlock`, with a key that works 1 time. Only `horch telemetry open` and `horch review` give out a key, in the link for the browser. `horch review` prints that link only with `--no-open` or when the browser does not start. The page keeps the token in memory only ([ADR 0280](../../docs/adr/0280-a-page-gets-its-write-token-only-from-a-link-that-works-1-time.md))
- `ui/` has no build step and no package manager. The files are embedded with `include_bytes!`
- `horch spawn` validates before it touches herdr ([ADR 0152](../../docs/adr/0152-horch-spawn-validates-before-it-touches-herdr.md))
- `horch spawn` plans first, then asks `Harness::launch_refusal` of the harness that the plan chose (`plan_on_a_harness_that_starts` in `src/cmd/spawn.rs`). A refusal marks the harness as broken for that spawn only and plans again: it writes no quota file and never reads as out of quota. With no fallback, the spawn fails with 1 line that names the cause
- `horch spawn` from a worker pane never runs without the worker's `spawn_only` and `sandbox` limits (`caller` in `src/cmd/spawn.rs`). `seat` finds the worker of a pane in the session records first, and uses the pane files only when no record names the pane. The limits come only from the brief whose digest is in that record ([ADR 0273](../../docs/adr/0273-a-record-about-a-pane-is-checked-before-horch-uses-it.md)). A brief with no resolved teammate takes them from the roster entry it names. A worker pane whose record, brief or roster entry cannot be read is refused. A worker pane has a session record that is not of an orchestrator, or a role with a brief file or a live session record. The orchestrator pane and a pane that `horch register` named without a spawn are not limited
- `horch done` records the work before it closes its own pane, and finishes inside the agent's 120 s command timeout ([ADR 0043](../../docs/adr/0043-horch-done-records-the-work-before-it-closes-its-own-pane.md), [ADR 0132](../../docs/adr/0132-horch-done-finishes-inside-the-agents-120-s-command-timeout.md))
- `horch install` places a real binary by rename ([ADR 0150](../../docs/adr/0150-horch-install-places-a-real-binary-by-rename.md))
- `horch install` first keeps the build in `<data root>/versions/<version>-<digest>/` (`src/cmd/versions.rs`). It then exits with 3 and leaves the bin folder as it is when the build would run a ledger migration that locks a live worker, finish run or watchdog of any fleet out (`step_back::update_refusal`). The check is before the first file in the bin folder, because an older updater runs this command and then goes on with the old horch. `horch fleet` and `horch orchestration` start again from the kept copy of their build, and an install never restarts a watchdog that runs from a kept copy ([ADR 0274](../../docs/adr/0274-the-ledger-can-go-1-schema-back.md), [ADR 0297](../../docs/adr/0297-an-older-horch-keeps-its-ledger-and-a-fleet-runs-from-the-folder-of-its-build.md))
- `src/cmd/taskledger/step_back_cmd.rs` holds `horch ledger step-back`, which runs before the ledger opens and starts no watchdog ([ADR 0274](../../docs/adr/0274-the-ledger-can-go-1-schema-back.md))
- `horch install` unpacks the `complexity-sweep.tar.gz` (`.zip` on Windows) that sits next to the running `horch` into `<install dir>/complexity-sweep/`, and the complexity-sweep step reads the analyser there before any plugin folder (`src/cmd/analyser.rs`, [ADR 0219](../../docs/adr/0219-a-release-archive-carries-the-complexity-analyser-as-1-nested-archive.md))
- `horch hook record` (`src/cmd/hook.rs`) runs before the normal parse in `main`. It always exits 0, even on a bad flag or a broken state root. It reads at most 256 KiB of stdin, waits at most 450 ms for the append to `hooks-YYYY-MM.jsonl`, and prints only the reply that the harness needs (`{}` or `{"decision":"allow"}` for Antigravity, else nothing). `HORCH_HOOK_SKIP=1` makes it a no-op
- `horch journal` (`src/cmd/journal.rs`) reads the task ledger, the session records, the hook month files and the summary month files from disk. It needs no collector and writes no file. `--json` prints the same `JournalDay` as `GET /api/journal`
- `horch hooks install`, `remove` and `status` (`src/cmd/hooks.rs`) only print what `horch_core::harness::hooks` returns, plus the 1-line reminder to approve the Codex hooks with `/hooks`
- `scripts/check-deps.sh` (`allowed_horch`) lists the only direct dependencies this crate may have

"The horch commands" section of `docs/adr/README.md` lists the other decisions.

## Work Guidance

- To add a command, follow `docs/recipes/add-command.md`
- `docs/command-flow.md` shows each command as a diagram, and which commands need herdr, a fleet or model money
- The spec of the web page and its HTTP API is `docs/specs/telemetry-ui.md`
- The Skill Graph view (`ui/views/skill-graph.js`) reads `GET /api/skill-graph/*` from the same server. It joins the graph of `horch_core::skill_graph` with the `skill_loads` that the collector tails from `skill-loads-*.jsonl` and the `skill_steps` rows of the task ledger. The skill and teammate routes also answer `searches`: how many recorded searches offered the item (`offered`) and how many of those offers a load or a spawn followed (`followed`). It renders with no sessions
- The Journal view (`ui/views/journal.js`) reads `GET /api/journal` with the date it shows and the Project filter, and reloads on each live update. A task or session row with a session record opens the Session drawer
- `GET /api/journal` (in `src/cmd/telemetry/server/api.rs`) returns the same `JournalDay` JSON as `horch journal --json`. A day that starts within `HOOK_MEMORY_DAYS` reads the collector's `SharedState::hooks`; an older day reads the month files. A bad `date`, `tz_offset` or `filter`, or a filter key other than 1 `project`, gives `400`
- `horch skills graph check`, `graph gaps` and `search` (in `src/cmd/skillscmd.rs`) only print what `skill_graph` returns. `horch skills read <id>` appends the step map and records 1 skill load; `--raw` and a named file print exact bytes

## Verification

- `cargo test -p horch --test all <file>::` for the command you changed
- `cargo test -p horch --test all -- parallel_map_cli:: shared_worktree_cli::` after you change `map_cmd.rs` or `group_cmd.rs`
- `cargo test -p horch-core --test all architecture_doc::` after you add or rename a file in `src/cmd/`
- `cargo test -p horch ui_assets_serve_every_file` after you change `ui/`
- `cargo test -p horch --bin horch cmd::review::` after you change `src/cmd/review/` or `review-ui/`. The `cmd` modules are in the bin target, so `--lib` runs none of their tests
- Web page end to end, after `cargo build --workspace --bins`: `cargo test -p horch-e2e --test all -- telemetry_ui_api:: telemetry_ui_security::`
- `cargo clippy -p horch --bins --release -- -D warnings`: `just install` builds release
- `node --test crates/horch/ui-tests/*.test.mjs` after you change `ui/`. The gate runs it through `scripts/script-tests.sh`. The `Runs` view has `ui-tests/runs-*.test.mjs`
- Run Board API end to end, after `cargo build --workspace --bins`: `cargo test -p horch-e2e --test all run_board_api::`

## Child KEYS Index

- None
