# Live checks

A live check proves a claim against a real tool on the operator's Mac: a
skill line, a doc sentence or a code path that a hermetic test cannot
reach (Unreal Engine, Blender, Xcode, a harness CLI, a real herdr session).
The gate (`scripts/phase-gate.sh`) never runs a live check. The gate stays
hermetic; a live check is re-run by hand when its tool changes.

Each family has 2 files:

- `scripts/live/<family>.sh`: the check. Re-runnable bash.
- `docs/live-checks/<family>.md`: the tracked result. The first lines say
  what the family proves, how to run it and what it needs.

## Run a live check

```bash
scripts/live/<family>.sh
```

Then append the dated result table to `docs/live-checks/<family>.md` and
commit that file. Keep the old tables.

A script:

- prints 1 line per step: `PASS <step>`, `FAIL <step>: <reason>` or
  `SKIP <step>: <reason>`. A missing tool is `SKIP`, not `FAIL`.
- exits non-zero if any step fails.
- writes only under `.worktrees/_scratch/live-<family>/` (git-ignored,
  inside the trusted folder; never `/tmp`), and removes large artifacts at
  the end.
- never reads, prints or sets `ANTHROPIC_API_KEY`, and starts every
  `claude` with `env -u ANTHROPIC_API_KEY`.

Warning: a step that starts a paid model session (a fleet worker, a
`claude -p`, a Codex run) costs tokens. Such a step has a 1-line task, and
its result row says so. `scripts/live/workflow.sh` is the 1 live check that
starts a new `horch fleet`, and so an orchestrator. It needs a ticket that
grants it, and it costs a paid run. No other live check starts one.

## Families

| family | script | result | proves | needs |
|---|---|---|---|---|
| unreal | `scripts/live/unreal.sh` | [unreal.md](unreal.md) | the `ue-build-verify` and `ue-editor-scripting` commands on the installed UE 5.9: a blank C++ project builds, 1 automation test and 1 Python commandlet run | Unreal Engine 5.9, Xcode; a full build can take up to 60 minutes |
| blender | `scripts/live/blender.sh` | [blender.md](blender.md) | the Blender skill helpers, the pinned Blender MCP server and 1 small asset end to end on the installed Blender | `/Applications/Blender.app`; the asset step uses a blender-artist worker (paid) |
| blender-mcp | `scripts/live/blender-mcp.sh` | [blender-mcp.md](blender-mcp.md) | the pinned ahujasid server of `blender-builder`, `blender-qa` and `blender-3d-printer`: the dependency set, telemetry off, and the denied tool names in `tools/list` | `uv`/`uvx`, `git`, network for the first download; no Blender, no model session |
| blender-3d-print | `scripts/live/blender-3d-print.sh` | [blender-3d-print.md](blender-3d-print.md) | the `blender-3d-print` scripts on fixture meshes built in Blender: each fixture fails its check, and the fix makes it pass | `/Applications/Blender.app`, `python3`; no network, no model session |
| apple | `scripts/live/apple.sh` | [apple.md](apple.md) | the MobileBuildMCP tool and workflow names that the Swift skills use; the Xcode agent-skills export on Xcode 27 | Xcode, `node`/`npx`, network for the first download; no model session |
| harnesses | `scripts/live/harnesses.sh` | [harnesses.md](harnesses.md) | the Antigravity, OpenCode, Prime and pi harness CLIs: launch, resume, trust and usage claims | each harness CLI and its login; a missing CLI is `SKIP` |
| telemetry | `scripts/live/telemetry.sh` | [telemetry.md](telemetry.md) | the telemetry spec's local acceptance steps (`docs/specs/telemetry.md` §17, L1 to L10) against real sessions | a herdr server; 2 steps spawn 1 worker each (paid); 2 steps need the operator |
| linux | `scripts/live/linux.sh` | [linux.md](linux.md) | `cargo test --workspace` on aarch64 Linux (the `procid` Linux paths) and Godot headless with `XDG_*` paths | Docker, with a running daemon or `colima`; `just test-linux` runs the test step |
| godot-csharp | `scripts/godot/live_csharp.sh` | [godot-csharp.md](godot-csharp.md) | a C# scene and a C# signal run headless on Godot .NET 4.7 (U-24) | Godot .NET 4.7 (`GODOT_MONO_PATH`, else `/Applications/Godot_mono.app`) and `dotnet`; no model session |
| godot-seats | none: 2 worker sessions | [godot-seats.md](godot-seats.md) | the `godot-gameplay-programmer` and `godot-qa-engineer` seats each do 1 real task on Godot 4.7.2 (Godot wave step 5): build Coin Dash headless, then test it with GUT | Godot 4.7.2; 2 worker sessions (paid); GUT from its release tarball (network) |
| godot-codex | `scripts/live/godot-codex.sh` | [godot-codex.md](godot-codex.md) | headless Godot 4.7.2 import, parse check, run and `--doctool` inside a Codex `workspace-write` sandbox, plain and with workspace-local `HOME`/`XDG_*` and the TLS bundle override | Godot 4.7.2; run it in a `codex-sol` pane to prove the sandbox (outside Codex it only proves the script); no model session beyond that pane |
| context | `scripts/live/context.sh` | [context.md](context.md) | the fleet context policy (`docs/specs/context-policy.md`: CTX-05, 06, 13, 15, 17, 18, 20, 26). Part A runs on `$HORCH_BIN` before the install. Part B (`LIVE_CONTEXT_PANES=1`, or `LIVE_CONTEXT_PART=b` for B only) checks the ledger after Claude and Codex pane steps. Part C (`LIVE_CONTEXT_PART=c`; `c5` for the pane steps) checks the OpenCode, pi and Prime readers, the canary, the Prime agent dir and the slice-2 worker panes | `jq`, `perl`, `python3`, `claude` and `codex` signed in (part A); part B needs a herdr server, the installed `horch` and a fleet; part A has paid steps A3, A5, A6, A8 (1 short session each); part C needs `opencode`, `pi`, `prime-agent` and `sqlite3`, and its pane steps need a herdr server |
| codex-cargo-home | none: `codex sandbox` commands in the result file | [codex-cargo-home.md](codex-cargo-home.md) | `cargo check` and `cargo clippy` in a Codex `fleet_write` sandbox, with a held and a new dependency, before and after the state-root `CARGO_HOME` fallback (GRS-17) | `codex`, `cargo`, network for the new dependency; no model session |
| sandbox-broker | `scripts/live/sandbox-broker.sh` | [sandbox-broker.md](sandbox-broker.md) | the broker of a sandboxed Claude pane: its `horch` commands, worktree, commit, conflict, land and push with no orchestrator help; its closed ledger folder and state root; the `horch` commands of the 3 teammates with `sandbox:` and `horch_access: full`; what an agy `auto` pane can do without a broker | `claude` and `agy` signed in, `codex`, the debug binaries (`cargo build --workspace --bins`); 4 Claude and 1 agy session (paid) |
| shared-chrome | `scripts/live/shared-chrome.sh` | [shared-chrome.md](shared-chrome.md) | `horch browser` against `chrome-headless-shell`: binary lookup, fleet isolation, idle stop, restart after `SIGKILL`, and `ui-prop-tester browser test` in shared mode | `HORCH_BROWSER_CHROME` or `npx`, plus `jq` and `cargo`; about 2 minutes after installation; no model session |
| shared-worktree | `scripts/live/shared-worktree.sh` | [shared-worktree.md](shared-worktree.md) | 2 real workers in 1 shared worktree: the computed group, the `Own` gate, a finish beside a dirty sibling, 1 group land, and the sandbox with 2 open worktree roots | `claude` signed in, `python3`, `zsh`, the debug binaries (`cargo build --workspace --bins`); 2 Claude sessions (paid); about 1 minute |
| hooks-claude | `scripts/live/hooks-claude.sh` | [hooks-claude.md](hooks-claude.md) | in the Claude Code TUI, a settings file, a plugin folder or a skill of a project starts no command in a horch pane, does not send the login to another host and does not switch off the hooks of `--settings`; a file that arrives after the start is a known limit; a `run` hook of horch denies a tool, `turn-gate` refuses the first stop with an open task and not the second, and a killed runner lets the turn end | `claude`, `git`, `python3`, the debug binaries (`cargo build --workspace --bins`); a fake model on localhost, no login, no paid call; about 75 s |
| hooks-agy | `scripts/live/hooks-agy.sh` | [hooks-agy.md](hooks-agy.md) | in the Antigravity TUI, the hooks of a project and of its plugins do not run in a horch pane, and a hook that horch cannot switch off stops the launch | `agy`, `git`, `python3`, the debug binaries (`cargo build --workspace --bins`); a fake model on localhost, no login, no paid call; about 30 s |
| hooks-codex | `scripts/live/hooks-codex.sh` | [hooks-codex.md](hooks-codex.md) | in the Codex TUI, the hooks of a project and of a plugin do not run in a horch pane and show no trust prompt, and a user hook with an approved hash still runs; a `run` hook of horch denies a tool, and `turn-gate` refuses the first stop with an open task and not the second | `codex`, `git`, `python3`, the debug binaries (`cargo build --workspace --bins`); a fake model on localhost, no login, no paid call; about 1 minute |
| hooks-pi | `scripts/live/hooks-pi.sh` | [hooks-pi.md](hooks-pi.md) | in the pi TUI, an extension of a project does not load in a horch pane; a `run` hook of horch denies a tool, and the text of a hook reaches the model; `turn-gate` refuses the first stop with an open task and not the second; a runner that hangs is stopped after 15 s and the tool runs | `pi`, `git`, `python3`, the debug binaries (`cargo build --workspace --bins`); a fake model on localhost, no login, no paid call; about 30 s |
| project-files | `scripts/live/project-files.sh` | [project-files.md](project-files.md) | in the Antigravity, Codex and pi TUIs, an MCP server, a shell setting or a broken config file of a project starts no command in a horch pane | `agy`, `codex`, `pi`, `git`, `python3`, the debug binaries (`cargo build --workspace --bins`); fake models on localhost, no login, no paid call; about 50 s |
| mutation-runs | none: `just mutants` | [mutation-runs.md](mutation-runs.md) | the tests of the skill graph modules catch the mutants of each whole file, and each miss is answered or equivalent (`docs/specs/mutation-tests.md`) | `cargo-mutants`; no model session |
| workflows | `scripts/live/workflow.sh <id>` | `workflows/<id>.md`, and [workflows/trial.md](workflows/trial.md) for a trial | 1 workflow fired for real on a small fixture: a real orchestrator and its workers, the 6 pass rules and the oracle of the fixture ([the workflows family](#the-workflows-family)) | `claude` signed in, `git`, `herdr`, `ruby`, the debug binaries (`cargo build --workspace --bins`) and the toolchain of the workflow; paid sessions |

A family whose result file does not exist yet has not run on this branch.

## The workflows family

```bash
scripts/live/workflow.sh <id> [--trial] [--limit <minutes>]
scripts/live/workflow.sh --verify <id> [--trial]
scripts/live/workflow.sh --score <run folder>
scripts/live/workflow.sh --self-test
```

- A fire appends 1 dated section of tables to its result file, and the last
  line is `Verdict: pass`, `Verdict: fail` or `Verdict: held by quota`. It
  never changes an older one.
- `--verify` exits 0 only when the newest section is equal to a new read of
  the scratch ledger and of the files, and the oracle passes again. A typed
  verdict fails.
- `--score` judges the kept ledger and files of an ended run again, with the
  rules of today. It starts no session and costs nothing. It appends a section
  that says `scored again on <date> with <commit>, no new run`, and refuses a
  folder with no `fire.json`, for example of a run that still works.
- Pass rule 3 asks that the final review ends with the accepting word that the
  `done_when` of its phase names: `accept`, `PASS` or `go`. The fixture of
  `wf-release-readiness` lacks a promised change, so its right word is `no-go`.
- `--self-test` runs the cases with a stub in place of the model and of
  herdr. It costs nothing.
- Exit 3 prints `SKIP <program>`. Exit 4 means that 20 fires already run, or that
  another fire holds the engine lock or writes the same result file.
- A permission prompt of a fleet pane that closes by itself in 5 minutes, with
  no answer, is no fault. The Run table lists each one with its task,
  teammate, command and seconds. It is a fault when it stays open longer, when
  1 phase has more than 3, or when the script types into its pane.
- The request of a fire ends with 1 sentence that names the workflow. A fire
  therefore tests the workflow, not the choice of a workflow. The section says
  `The request named the workflow: yes`. A section without that line means `no`.
- Pass rule 1 asks that the phase tasks come from that workflow. A task that the
  orchestrator queued beside them needs a reason in the ledger: a cancel reason,
  text in the `## Context` or `## Evidence` section of its ticket, or a
  `## Goal` that names the task, the phase or the finding behind it (`T-11`,
  `phase 06`, `F2`). The Run table lists each one with its reason. It never stands in for a phase.
  A task queued with `--phase research`, `plan`, `implementation` or
  `validation` names no workflow and is such a task. Each other `--phase` value
  that is no phase of the workflow fails rule 1.
- Before the tasks are queued, the script gives the intake answers only for a
  question that names an intake input: it quotes the question of that input, or
  writes its id. An id without `_` counts only as `` `id` ``, `(id)` or `id=`.
  After the tasks are queued it answers only the gates.
- The script answers a gate only after a turn of the orchestrator that ended
  after it got the QUESTION of that gate, or that started after the QUESTION.
  When the last message of the turn asks something that is not the text of the
  gate, the reply names the gate.
- A question that no gate of the workflow names and that gets no answers gets no
  reply, and the Run table lists it. It is no fault when the run had already
  settled, or when no task waited for it and the run settled without an answer.
  When exactly 1 gate is held and the question is in a turn that answers it, the
  question counts as that gate.
- A fire that waits 20 minutes on such a question, while no task runs, ends as
  `unanswered question` with `Verdict: fail`.
- A deliverable that only skipped phases declare is not asked for. The Run table
  lists each one.
- Exit 5 and `Verdict: held by quota`: the fire reached its limit while
  `horch` refused a worker for the pace or the usage of a pool, and no worker
  ran. This is no failure of the workflow. Run it again later.
- A fire does not start when `horch route` would send a Claude task of the
  workflow to another pool or refuse it, or when the pace of the Claude pool is
  above `auto_spawn_max_pace` of the fire. It prints `HELD` with the numbers,
  exits 5 and writes no section.
- A fire writes its run folder under `.worktrees/_scratch/live-workflow-<id>/`
  of the main checkout and its state under `~/.local/state/hwf/`. Keep both
  until the result is accepted. `horch` also records trust for the scratch
  project in `~/.claude.json`.
- A fire writes `auto_spawn_max_load_factor` 4 and `auto_spawn_max_pace` 3
  into the `policy.json` of its own state folder, never into the real one, so
  that it also spawns workers on a busy machine and above the usual usage pace.
  The operator allowed the pace on 2026-12-27. It spends the weekly quota
  faster. The evidence names both values.
- macOS cuts a line at 1024 bytes when the shell of a new pane does not read
  yet. A fire therefore types a longer launch command as `. <file>`.

## Result file format

The header, then 1 dated table for each run, newest last:

```markdown
## 2026-10-06

| step | claim it proves | tool version | result | evidence |
|---|---|---|---|---|
| <step> | <claim>, in `<file>` | <tool> <version> | PASS | <observed fact> |
```

- step: the script's step name, as in its `PASS`/`FAIL`/`SKIP` line.
- claim it proves: the skill, doc or code path, with the file.
- tool version: the exact version the step ran against.
- result: `PASS`, `FAIL` or `SKIP`.
- evidence: a short observed fact (a count, an exit code, a log line). Say
  here when the step started a paid model session.

A step that disproves a claim gets the claim fixed in the same unit. A
step that proves a claim marked "unverified" removes the marker and cites
the result file.

## Other checks outside the gate

The `horch smoke` commands and `just verify-perf` also run outside the
gate. [testing-and-gates.md](../testing-and-gates.md) lists them.
