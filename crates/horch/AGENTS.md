# horch (the CLI)

## Purpose

The `horch` binary. It parses flags, builds a `RuntimeContext`, calls `horch-core` and prints the result. It also holds the telemetry web server and its page.

## Ownership

- `src/main.rs`, `src/bootstrap.rs` (the one read of the process environment), `src/exit.rs` (exit codes), `src/output.rs` (stdout without a panic on a closed pipe)
- `src/cmd/`: 1 file or folder per command group. `docs/architecture.md` has the table
- `src/cmd/telemetry/`: `horch telemetry`, the collector loop and the HTTP/1.1 server on `127.0.0.1` (`server/http.rs`: 1 thread per connection, at most 64 connections, 30 s for each request head and body, a strict parser; the rules are in ADR 0201)
- `src/cmd/review/server.rs`: the review page HTTP server on `127.0.0.1`. It reuses `server/http.rs` and `server/security.rs` of the telemetry server, and adds the `X-Horch-Review: 1` header check on every `POST`
- `ui/`: the telemetry web page, in plain ES modules and CSS with no build step
- `review-ui/`: the review page, in plain ES modules and CSS with no build step
- `ui-tests/`: the `node --test` suites of the page's modules, 1 `<module>.test.mjs` per area
- `tests/`: integration tests that run the real binary, and `tests/oracles/` for `horch skills` and `horch sessions` output
- The domain logic belongs to `crates/horch-core`. Keep this crate thin

## Local Contracts

- The binary reads its environment only in `src/bootstrap.rs` ([ADR 0157](../../docs/adr/0157-the-horch-binary-reads-its-environment-only-in-bootstrap.md))
- No `set_var(` or `remove_var(` in this crate (`arc_06_env_mutation_sites_reduced` in `crates/horch-core/tests/arch_scan.rs`)
- Pick an exit code from `src/exit.rs` by the type of the error, never by its message text
- Bulk output exits quietly on a closed pipe. Print through `src/output.rs` ([ADR 0140](../../docs/adr/0140-bulk-output-exits-quietly-on-a-closed-pipe.md))
- Every entry in `src/cmd/` needs a row in `docs/architecture.md`. `every_cli_file_has_a_row_in_the_architecture_doc` fails without one, and it fails on any other file in that folder
- Every file in `ui/` except `index.html` must be a `.js` or `.css` file in the asset table of `src/cmd/telemetry/server/assets.rs`. `ui_assets_serve_every_file` fails on any other file
- Every file in `review-ui/` except `index.html` must be a `.js` or `.css` file in the asset table of `src/cmd/review/assets.rs`. `rev_ui_assets_serve_every_file` fails on any other file
- The telemetry server calls a pane host only in `src/cmd/telemetry/server/agents.rs`: read-only pane lists for `GET /api/agents`, and 1 `agent_focus` per `POST /api/focus` ([ADR 0210](../../docs/adr/0210-the-collector-focuses-a-pane-only-when-the-operator-clicks-jump.md)). No tick moves focus
- `ui/` has no build step and no package manager. The files are embedded with `include_bytes!`
- `horch spawn` validates before it touches herdr ([ADR 0152](../../docs/adr/0152-horch-spawn-validates-before-it-touches-herdr.md))
- `horch spawn` from a worker pane never runs without the worker's `spawn_only` and `sandbox` limits (`caller` in `src/cmd/spawn.rs`). A brief with no resolved teammate takes them from the roster entry it names. A worker pane whose brief or roster entry cannot be read is refused. A worker pane is a role other than `orchestrator` with a brief file or a live execution record. The orchestrator pane and a pane that `horch register` named without a spawn are not limited
- `horch done` records the work before it closes its own pane, and finishes inside the agent's 120 s command timeout ([ADR 0043](../../docs/adr/0043-horch-done-records-the-work-before-it-closes-its-own-pane.md), [ADR 0132](../../docs/adr/0132-horch-done-finishes-inside-the-agents-120-s-command-timeout.md))
- `horch install` places a real binary by rename ([ADR 0150](../../docs/adr/0150-horch-install-places-a-real-binary-by-rename.md))
- `horch install` unpacks the `complexity-sweep.tar.gz` (`.zip` on Windows) that sits next to the running `horch` into `<install dir>/complexity-sweep/`, and the complexity-sweep step reads the analyser there before any plugin folder (`src/cmd/analyser.rs`, [ADR 0219](../../docs/adr/0219-a-release-archive-carries-the-complexity-analyser-as-1-nested-archive.md))
- `horch hook` (`src/cmd/hook.rs`) runs before the normal parse in `main`. It always exits 0, even on a bad flag or a broken state root. It reads at most 256 KiB of stdin, waits at most 450 ms for the append to `hooks-YYYY-MM.jsonl`, and prints only the reply that the harness needs (`{}` or `{"decision":"allow"}` for Antigravity, else nothing). `HORCH_HOOK_SKIP=1` makes it a no-op
- `horch journal` (`src/cmd/journal.rs`) reads the task ledger, the session records, the hook month files and the summary month files from disk. It needs no collector and writes no file. `--json` prints the same `JournalDay` as `GET /api/journal`
- `horch hooks install`, `remove` and `status` (`src/cmd/hooks.rs`) only print what `horch_core::harness::hooks` returns, plus the 1-line reminder to approve the Codex hooks with `/hooks`
- `scripts/check-deps.sh` (`allowed_horch`) lists the only direct dependencies this crate may have

"The horch commands" section of `docs/adr/README.md` lists the other decisions (0136 to 0161).

## Work Guidance

- To add a command, follow `docs/recipes/add-command.md`
- `docs/command-flow.md` shows each command as a diagram, and which commands need herdr, a fleet or model money
- The spec of the web page and its HTTP API is `docs/specs/telemetry-ui.md`
- The Skill Graph view (`ui/views/skill-graph.js`) reads `GET /api/skill-graph/*` from the same server. It joins the graph of `horch_core::skill_graph` with the `skill_loads` that the collector tails from `skill-loads-*.jsonl` and the `skill_steps` rows of the task ledger. It renders with no sessions
- The Journal view (`ui/views/journal.js`) reads `GET /api/journal` with the date it shows and the Project filter, and reloads on each live update. A task or session row with a session record opens the Session drawer
- `GET /api/journal` (in `src/cmd/telemetry/server/api.rs`) returns the same `JournalDay` JSON as `horch journal --json`. A day that starts within `HOOK_MEMORY_DAYS` reads the collector's `SharedState::hooks`; an older day reads the month files. A bad `date`, `tz_offset` or `filter`, or a filter key other than 1 `project`, gives `400`
- `horch skills graph check`, `graph gaps` and `search` (in `src/cmd/skillscmd.rs`) only print what `skill_graph` returns. `horch skills read <id>` appends the step map and records 1 skill load; `--raw` and a named file print exact bytes

## Verification

- `cargo test -p horch --test all <file>::` for the command you changed
- `cargo test -p horch-core --test all architecture_doc::` after you add or rename a file in `src/cmd/`
- `cargo test -p horch ui_assets_serve_every_file` after you change `ui/`
- `cargo test -p horch --bin horch cmd::review::` after you change `src/cmd/review/` or `review-ui/`. The `cmd` modules are in the bin target, so `--lib` runs none of their tests
- Web page end to end, after `cargo build --workspace --bins`: `cargo test -p horch-e2e --test all -- telemetry_ui_api:: telemetry_ui_security::`
- `cargo clippy -p horch --bins --release -- -D warnings`: `just install` builds release
- `node --test crates/horch/ui-tests/*.test.mjs` after you change `ui/`. The gate runs it through `scripts/script-tests.sh`

## Child KEYS Index

- None
