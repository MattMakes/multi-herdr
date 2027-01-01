# multi-herdr

"horch" multi-agent orchestration layouts for [herdr](https://herdr.dev) —
supporting both the `herdr` TUI server and `herdr-core` (`hc`) plus the Herdr
desktop app (`herdr-app`) — in Rust.

Three binaries, no runtime dependencies beyond the pane host (`herdr` or `hc` +
`herdr-app`) itself. No bash, no jq, no
Node required by horch itself. It runs on macOS, Linux and Windows; Codex phase
skills currently require macOS/Linux or WSL. A `justfile` at
the repo root wraps the common ones for people who like typing `just
herdr-fleet`, but it's optional sugar over `horch`, not a dependency.

| binary            | what it does                                              |
|-------------------|-----------------------------------------------------------|
| `horch`           | Build and drive multi-agent herdr workspaces              |
| `herdr-install`   | Install the latest Herdr CLI                              |
| `herdr-docs-sync` | Mirror the Herdr docs into `herdr-docs/`                  |

## How it works

### How work is done

You give 1 orchestrator pane a brief. It queues the work on the task ledger,
spawns the workers the work needs, and each worker lands its own branch. The
run ends in 1 pull request to `main`; a merge with a changelog line becomes a
release.

```text
operator: a brief, or a rough idea
  |
  v
+-----------------------------+  rough idea  +-----------------------------+
| orchestrator pane           |------------->| spec-writer   -> spec.md    |
|   horch fleet               |<-------------| ticket-writer -> MAP.md     |
+-----------------------------+   tickets    +-----------------------------+
  | horch ledger add-map --dry-run MAP.md   check every ticket, queue nothing
  | horch ledger run new <slug> [--check "<cmd>"]   run branch fleet/<slug>
  | horch ledger add-map MAP.md   (or horch ledger add --file <ticket> ...)
  | horch ledger plan-workers           how many workers of each persona
  | horch spawn <persona>               1 pane per worker, no task text
  v
+--------------------------------------------------------------------------+
| task ledger  ~/.horch/ledger.sqlite3: tasks, workers, steps, events      |
+--------------------------------------------------------------------------+
  | horch ledger claim                        ^ horch ledger progress
  v                                           |
+-------------------------+  +-------------------------+
| worker                  |  | worker                  |  ...
| horch ledger worktree   |  | its own worktree under  |
|   new | scratch | drop  |  | .worktrees/             |
+-------------------------+  +-------------------------+
  | horch tell orchestrator "..." --> channel relay, else a typed line
  |                               --> horch inbox in the orchestrator pane
  | the run's watchdog wakes the orchestrator: a question, a stall,
  | a dead worker, tasks that can start, reviews in, the run settled
  v
  horch ledger finish   check, comment-sweep (a comment-remover deletes
                        the comments the task added), code-sweep (horch
                        spawns the reviewers), complexity-sweep, recheck,
                        land (onto fleet/<slug>), pr, cleanup
  horch ledger done "<summary>"         closes the worker's pane
  (or horch ledger handoff <path>: the task goes back to the queue first)
  |
  v
  fleet/<slug> -- 1 pull request to main; each task writes its section
  | horch ledger run gate               the run check on the run-branch tip
  v
  you merge --> CI --> auto-release, only when CHANGELOG.md has
                       entries under ## Unreleased --> release
  | horch ledger run close   needs a settled run, a passing gate on the
                             tip, and a merged PR (or --pr-declined)

  parked worktrees (not landed, cancelled, cleanup failed, unknown):
  horch fleet starts worktree-steward --> horch worktree triage
  --> you fill in each Decision --> horch worktree triage apply
  (horch ledger run close refuses while 1 has no decision)
```

Pull is the only dispatch model: `horch spawn` takes no task text, and every
worker claims its task. A one-off goes through `horch ledger task "<title>"
--persona <p>`, which queues it in the workspace's solo run `solo-<title>` and prints
the spawn line. The deep sections: [The task ledger](#the-task-ledger),
[How the panes talk](#how-the-panes-talk),
[From a rough idea to tickets](#from-a-rough-idea-to-tickets),
[Releases](#releases), [docs/fleet-workflow.md](docs/fleet-workflow.md) and
[docs/command-flow.md](docs/command-flow.md).

### How work is checked

Work goes to the next layer only when its layer passes. Layers 1 to 4 run
on your machine; layers 5 and 6 run on GitHub.

```text
+--------------------------------------------------------------------------+
| 1 focused tests        worker, while it works                            |
|   cargo test -p <crate> --test <file>; only the tests it touches         |
+--------------------------------------------------------------------------+
  v
+--------------------------------------------------------------------------+
| 2 horch ledger finish  horch, in the worker's worktree                   |
|   check             the task's check, else the run's (run new --check);  |
|                     no check means no land, unless **Check:** none       |
|   comment-sweep     a comment-remover deletes the comments on the lines  |
|                     the task changed, and commits in the work folder     |
|   code-sweep        horch spawns the reviewers; Review none 0, light 1,  |
|                     full at most 3 rounds; Critical fails, Important     |
|                     fails until fixed, answered (F<n>) or waived         |
|   complexity-sweep  the analyser on the changed files; no changed        |
|                     function may have a violation                        |
|   recheck           the check again                                      |
|   land              rebase onto the run branch, the check, fast-forward  |
|                     under the land lock, push                            |
|   pr / cleanup      the task's PR section; remove the worktree safely    |
+--------------------------------------------------------------------------+
  v
+--------------------------------------------------------------------------+
| 3 done guards          horch, when the worker runs done                  |
|   horch ledger done refuses until every finish step passed               |
|   horch done refuses an open worktree claim (--unlanded is the last      |
|   resort) and reports unregistered worktrees that hold commits           |
|   a landed claim whose folder still holds work reopens                   |
+--------------------------------------------------------------------------+
  v
+--------------------------------------------------------------------------+
| 4 full gate            horch ledger run gate, before the merge           |
|   HORCH_REQUIRE_GIT=1 HORCH_REQUIRE_SQLITE=1 just gate                   |
|   scripts/phase-gate.sh, 14 steps: the spec-marker scan, the comment     |
|   ban, fmt, build, clippy (debug and --release), rustdoc, every test,    |
|   teammates --check, check-req-coverage.sh, check-deps.sh, the           |
|   telemetry e2e, the Godot skill checks                                  |
+--------------------------------------------------------------------------+
  v
+--------------------------------------------------------------------------+
| 5 CI on the PR         GitHub, .github/workflows/ci.yml                  |
|   test (ubuntu-latest), test (macos-15)  cargo test --workspace --locked |
|   build-windows       cargo build --workspace --locked                   |
|   comments            scripts/comments/comment_lint.py check             |
|   docs                cargo doc --workspace --no-deps --all-features     |
|                       --locked, with RUSTDOCFLAGS=-D warnings            |
|   release-lint        cargo clippy --workspace --bins --release          |
|                       --locked -- -D warnings                            |
|   deny                cargo deny check advisories sources                |
+--------------------------------------------------------------------------+
  v
+--------------------------------------------------------------------------+
| 6 release              GitHub, after CI passes on main                   |
|   auto-release.yml  bump from the PR labels, scripts/release-prepare.sh, |
|                     commit "Release vX.Y.Z", tag, push                   |
|   release.yml       tag = Cargo.toml version; cargo build --release      |
|                     --locked for 5 targets; the complexity analyser in   |
|                     each archive; SHA256SUMS; notes from CHANGELOG.md;   |
|                     gh release create                                    |
|   release-retry.yml re-runs a CI or release job that no runner took      |
+--------------------------------------------------------------------------+
```

- The check of a ledger task runs at `check`, at `recheck` and again inside
  `land`, after the rebase. When nothing changed since it passed, also during a
  wait for a review, it does not run again, and the step says `passed on the
  same code at <time>`. It is killed after 1200 s unless the task sets
  `--check-timeout`. A fix that a worker queued with `horch ledger debug` gets
  24 hours.
- The check of a Codex pane or of a sandboxed Claude pane runs in the Codex
  sandbox and gets few variables. A check that needs another one sets it in its
  command: `JAVA_HOME=/opt/jdk ./gradlew test`. The list is in
  [docs/fleet-workflow.md](docs/fleet-workflow.md#the-variables-of-a-check).
- Outside a ledger run, `horch worktree land --check "<command>"` does layer
  2 in 1 command: rebase, the check, fast-forward, then cleanup. A cleanup
  that fails after the fast-forward prints `horch: NOTE:` with the command to
  finish it. The work counts as landed.
- `scripts/check-req-coverage.sh` runs only locally, in `just gate` and
  `just verify`. CI does not run it, so run the gate before the PR.
- Run the full gate on the run branch tip in its own checkout, not in the
  shared main checkout, where other workers have uncommitted edits. Never run
  it under `git rebase -x`.

See [docs/testing-and-gates.md](docs/testing-and-gates.md) and
[Tests](#tests).

### What you can turn on and off

| capability | default | turn it on | turn it off | where |
|---|---|---|---|---|
| Pane host backend | `hc` inside a Herdr desktop app terminal; `herdr` everywhere else | `--backend hc`, or `HORCH_BACKEND=hc` | `--backend herdr`, or `HORCH_BACKEND=herdr` | global flag, environment |
| Update horch and the agent CLIs at fleet start | on | - | `--no-update`, or `HORCH_NO_UPDATE=1` | `horch fleet` / `horch orchestration` flag, environment |
| Release cooldown of the agent CLI updates | 7 days | `HORCH_UPDATE_COOLDOWN_DAYS=<days>` | `HORCH_UPDATE_COOLDOWN_DAYS=0` | environment |
| Stale-binary warning of `doctor`, `spawn`, `inbox` | on | - | `HORCH_NO_SELF_CHECK=1` | environment |
| Automatic tiling after spawn and done | on | - | `HORCH_TILE=0` (or `false`, `no`, `off`); `horch spawn --no-tile` | environment, flag |
| Usage-limit gate of `horch spawn` | `auto` | - | `HORCH_BALANCE=advise` or `off`; `balance_mode` in `<state root>/policy.json`; `--force` for 1 spawn | environment, file, flag |
| Fallback teammate when a pool is short | on | - | `horch spawn --exact` | flag |
| Stale-state sweep | at most once an hour, 3 s, at `fleet` and `spawn` | `horch doctor --clean` sweeps now | no switch | flag |
| Language rules for each teammate | on, when a rule file exists | `horch rules add <file>` | `horch rules archive <id>` for 1 rule; `claude_mirror: false` and `horch rules sync --remove` for the Claude mirror | command, `config.yaml` of a rule store |
| Hooks of the teammates | what `horch hook list --teammate <name>` prints | the key `hooks` in the teammate file; `horch hook on <id>` | `horch hook off <id>` or `horch hook off all`, with `--task T-<n>` for 1 task of the active run (`--run <run>` for another run) | teammate file, command, `~/.config/horch/hooks.yaml` |
| Project facts in later briefs and claims | none | `horch note --fact "<fact>"` | no switch | command |
| Phase skill catalog | the teammate's `phase:` | `horch spawn --phase <phase>`, or `phase:` | no `phase:` and no `--phase` | flag, teammate file |
| The operator's Claude plugins | on (`inherit_plugins: true`) | `plugin_dirs`, `plugin_skills` add back what a teammate needs | `inherit_plugins: false` | teammate file |
| All slash commands and skills | on | - | `disable_skills: true` | teammate file |
| 1 skill, by name | on | - | `disabled_skills: [<name>]` | teammate file |
| Skills synced from claude.ai | off | `inherit_claudeai_skills: true` | default | teammate file |
| MCP servers | the operator's config | `mcp_servers: {...}`, `mcp_config_files` | `mcp_servers: {}` (exactly 0) | teammate file |
| Tools | the agent's own set | `tools:`, `allowed_tools:` | `disallowed_tools:` | teammate file |
| Subagents in a fleet pane | off (`disallowed_tools: [Agent]`) | `allow_subagents: true` (nothing shipped sets it) | default | teammate file |
| Worker reports through the channel relay | on for both orchestrators | `worker_channel: true` (orchestrators only) | `worker_channel: false`: reports are typed | teammate file |
| Claude Remote Control | on in `orchestrator`, off in every worker | `remote_control: true` (orchestrators only) | `remote_control: false` | teammate file |
| Context-watch base of 1 teammate | the fleet base | `compact_at: <tokens>` (50,000 to 1,000,000) | no `compact_at` | teammate file |
| Native auto-compact window | your own setting, else `compact_window` or `_base/context-windows.md` | `compact_window: <tokens>` | set your own (`CLAUDE_CODE_AUTO_COMPACT_WINDOW`, `model_auto_compact_token_limit`): horch then applies nothing | teammate file, your config |
| "Trains on your input" warning | off | `trains_on_input: true` | default | teammate file |
| Offer a teammate only in matching projects | offered everywhere | `offer_when: [<glob>]` | no `offer_when` | teammate file |
| Your own or changed teammates | the compiled-in roster | a file in `~/.config/horch/teammates/` or `$HORCH_TEAMMATES_DIR` (same name wins) | remove the file | directory |
| Finish steps of a run | all 7 | `horch ledger run new <slug> --steps <list>` | leave a step out of `--steps` | flag |
| Shared checkout instead of a worktree | worktree | `horch ledger add --shared` | default | flag |
| A release on merge | only with `## Unreleased` entries | a `CHANGELOG.md` line | an empty `## Unreleased` | `CHANGELOG.md` |
| Release size | patch | PR label `release:minor` or `release:major` | no label | GitHub label |

The deep sections: [Starting agents clean](#starting-agents-clean),
[Context watch](#context-watch),
[Updating the agent CLIs](#updating-the-agent-clis),
[Release cooldown](#release-cooldown) and [Environment](#environment).

## Getting started

Install a prebuilt release. No Rust toolchain needed.

macOS and Linux:

```bash
curl -fsSL https://raw.githubusercontent.com/MattMakes/multi-herdr/main/scripts/install.sh | sh
```

Windows (PowerShell):

```powershell
irm https://raw.githubusercontent.com/MattMakes/multi-herdr/main/scripts/install.ps1 | iex
```

`horch fleet` and `horch orchestration` keep it current: before the first
pane starts, they check for a newer release (at most once a day), install
it, and restart on it. `--no-update` or `HORCH_NO_UPDATE=1` skips this, and
a failed update starts the fleet on the version you have. You can also
update by hand with `horch self-update`. A horch run from a cargo `target/`
folder gets a notice instead. A `just install` copy is updated like a release
one, but only when a release is newer than its version.

An update does not disturb a fleet that runs. `horch install` keeps each
build in its own folder under `~/.local/share/horch/versions/`, and a fleet
runs every horch command from the folder of the build that started it, so 2
fleets can run 2 versions side by side. An older horch keeps using the task
ledger after a newer one changed it, unless the change is one that it cannot
work with. Such a release is kept but not put in use while a worker, a finish
run or a watchdog of a fleet runs: the install names them and exits with 3, and the next
fleet start with no fleet running puts it in use.
`HORCH_ALLOW_LEDGER_MIGRATE=1` installs it at once.

If you download an archive in a browser on macOS, clear the quarantine flag
before you run it: `xattr -d com.apple.quarantine horch herdr-install`.

### Pick and start your pane host first

`horch` (and the `herdr-fleet` launcher) connects to one of **two separate
terminal hosts**. They are independent daemons with **no bridge between them**,
and neither `horch fleet` nor `herdr-fleet` starts a server for you — start the
one you want first:

- **Herdr desktop app (`hc` backend):** powered by `herdr-core` (`hc` +
  `herdr-app`). Open the Herdr desktop app before starting a fleet. Terminals
  live in `herdr-core` — visible in the Herdr app and `hc ls`, **not** in the
  `herdr` CLI/TUI.
- **`herdr` CLI/TUI (`herdr` backend):** powered by `herdr server`. Install it
  with `herdr-install` if you do not have it yet, then launch `herdr` or run
  `herdr server` headless. Terminals live in `herdr server` — visible in the
  `herdr` CLI/TUI, **not** in the Herdr desktop app or `hc ls`.

Which host `horch` / `herdr-fleet` talks to depends on the flag and the terminal
you run it from:

- **`horch fleet`** / **`herdr-fleet`** (no flag):
  - Inside a **Herdr desktop app** terminal (`HC_TERMINAL_ID` is set) → uses
    **`hc`** (`herdr-core` + the Herdr desktop app).
  - Anywhere else (Ghostty, iTerm, Terminal.app, `herdr` TUI, etc.) → uses
    **`herdr`** (`herdr server` / CLI/TUI).
- **`horch fleet --backend herdr`** / **`herdr-fleet --backend herdr`** (or
  `HORCH_BACKEND=herdr`) → always uses **`herdr server`** (the `herdr`
  CLI/TUI), even from inside a Herdr desktop app terminal.
- **`horch fleet --backend hc`** / **`herdr-fleet --backend hc`** (or
  `HORCH_BACKEND=hc`) → always uses **`herdr-core` + the Herdr desktop app**,
  from any terminal.

`horch doctor` and `horch smoke` follow the exact same rules (pass
`--backend hc` or `--backend herdr` to check a specific host).

### From source (contributors)

Build and put the binaries on your PATH:

```bash
cargo build --release
./target/release/herdr-install          # if you want the herdr CLI/TUI server and do not have it yet
./target/release/horch install          # copies horch to ~/.local/bin
```

`horch install` prints what to add to your PATH if the directory is not already
on it. On Windows the default install directory is
`%LOCALAPPDATA%\Programs\horch`.

Then check your setup and verify the machinery end to end:

```bash
horch doctor                  # checks the resolved host (add --backend hc or --backend herdr to pick one)
horch smoke messaging         # 2-pane check of the messaging primitives, no agents
horch smoke fleet             # full spawn -> ledger -> report -> self-close check
```

`horch doctor` stops with an error when the resolved pane host (`herdr`, or `hc`
+ `herdr-app`) is missing or unreachable. It then prints a warning, and still exits 0, for a roster problem,
for a host tool that an offered teammate needs (`xcodebuild` for the Swift
team), and for a setting that overrides every teammate's effort. Run it from
your project directory: it counts the teammates the orchestrator would be
offered there.

When an offered teammate carries the skill `humanize-code`, `horch doctor` also
warns about each tool that the skill needs and that is missing:

- `python3 not found on PATH (skill humanize-code of <teammates>): no lane runs. Install Python 3.9 or newer.`
- `node not found on PATH. <how to install> (skill humanize-code of <teammates>): lane C (complexity) does not run. Lanes A and S run.`
- `the complexity analyser is not at <dir>/complexity-sweep (skill humanize-code of <teammates>): lane C does not run. Fix: horch self-update`

Doctor also tests delivery in a temporary two-pane workspace and checks the
Docker, MCP commands and sandbox support that offered teammates need. It warns
about a non-Anthropic Claude proxy host. Fleet startup queues an acknowledgement
probe; a warning leaves that probe pending for the courier. Startup prints the
running version, and `doctor`, `spawn` and `inbox` warn about known stale binaries
without a network check. `HORCH_NO_SELF_CHECK=1` silences that warning.

Doctor ends with a count of stale state, by kind: spool files older than 7
days, sockets that no relay answers, the registry and mail dirs of workspaces
that herdr no longer lists, the skill bundles and Codex homes of finished
workers, `write_atomic` temp files of dead processes, and `working` records
whose pane is gone. It removes nothing. `horch doctor --clean` removes them at
once. `horch fleet` and `horch spawn` run the same sweep at most once an hour,
for at most 3 seconds. The sweep keeps everything when herdr does not answer,
and keeps state whose owner is live or unknown.

Both smoke checks spend no LLM tokens and clean up after themselves. They leave
the scratch workspace open when they fail, so you can look at it.

Day to day: `just install` once, then run `herdr-fleet` from any project (see
[Choosing a pane host](#choosing-a-pane-host-herdr-vs-hc) below). To pick up new
changes, run `git pull` yourself, then `just install` again.

## Releases

Releases are automatic. When a merge to `main` leaves entries under
`## Unreleased` in `CHANGELOG.md`, the `auto-release` workflow waits until CI
passes on `main`. It then bumps the version, moves those entries under `## vX.Y.Z - <date>`, commits
`Release vX.Y.Z` to `main` and tags it. It then runs the `release` workflow,
which builds 5 targets (macOS arm64 and x86_64, Linux arm64 and x86_64,
Windows x86_64) and publishes them to a GitHub release with a `SHA256SUMS`
file. The changelog section becomes the release notes.

- A merge with an empty `## Unreleased` (docs, CI, refactors) is not a
  release, and users get no update notice for it.
- The bump is a patch. Label the PR `release:minor` or `release:major` for a
  bigger one.
- `/push-pr` opens the PR and adds the changelog line for a user-visible
  change. `/release` follows a published release and checks its assets.

## Running a fleet

```bash
cd ~/your-project
horch fleet            # Claude Code on Opus orchestrates (the default)
horch fleet fable      # Claude Code on Fable, for work that needs the top tier
horch fleet astra      # Codex on Astra (`codex` says the same)
horch fleet sol        # Codex on Sol
```

`cc` and `claude` still work and mean `opus`. The `herdr-fleet` launcher takes
the same words and flags (for example `herdr-fleet sol`).

### Choosing a pane host (`herdr` vs `hc`)

The `herdr` CLI/TUI server (`herdr`) and the Herdr desktop app (`hc` /
`herdr-core`) are **two separate daemons with no bridge between them**. Panes
started on `hc` appear in the Herdr desktop app and `hc ls` (not in the `herdr`
CLI/TUI); panes started on `herdr` appear in the `herdr` CLI/TUI (not in the
Herdr desktop app or `hc ls`). Both can run side by side on the same machine.

Neither `horch fleet` nor `herdr-fleet` starts `herdr server` or `herdr-core`
for you — open the Herdr desktop app (for `hc`) or start `herdr` / `herdr
server` (for `herdr`) first, then launch:

```bash
# Auto-detect from the terminal you run in:
#   inside a Herdr desktop app terminal -> hc (herdr-core + Herdr desktop app)
#   anywhere else (Ghostty, iTerm, herdr TUI, ...) -> herdr (herdr server / TUI)
horch fleet                      # or: herdr-fleet

# Always use herdr server (the herdr CLI/TUI), even inside a Herdr app terminal:
horch fleet --backend herdr      # or: herdr-fleet --backend herdr

# Always use herdr-core + the Herdr desktop app, from any terminal:
horch fleet --backend hc         # or: herdr-fleet --backend hc
```

You can also set a shell default with `export HORCH_BACKEND=hc` or
`export HORCH_BACKEND=herdr`. `--backend` always wins over `HORCH_BACKEND` and
terminal auto-detection.

### Pane host differences (`hc` vs `herdr`)

| behavior | `herdr` (TUI server) | `hc` (`herdr-core` + `herdr-app`) |
|---|---|---|
| layout and tiling | `horch tile` / `horch balance` resize and reflow panes; `horch layout` shows geometry | the same worker tabs `workers 1`, `workers 2`, ... with up to 6 workers in 2 rows and 3 even columns, kept even after each spawn and close; `tile` and `balance` even out the worker tabs and move no worker to another tab; `layout` prints the share of each pane, and its cells only for the shown tab |
| window closed | headless `herdr server` can start and run fleets | a running fleet continues via `hc` (spawns fall back to labelled `hc run` and are adopted when Herdr reopens); starting a new fleet needs an open Herdr app window |
| supported worker harnesses | all roster harnesses | harnesses that report OSC 7501 status under `hc` (`claude`, `codex`, `antigravity`, plus `smoke`); others are refused before creating a pane |
| Codex launch | standard `codex` | adds `--no-daemon` and passes `HORCH_BACKEND` / `HC_*` variables to the channel MCP server |
| Claude Bash sandbox | allows `$HERDR_SOCKET_PATH` | allows the `herdr-core` and `herdr-app` sockets so `horch` commands work; because `herdr-core` can run programs outside the sandbox, Bash is not contained on `hc` (see [ADR 0003](docs/adr/0003-two-pane-hosts-behind-one-handle.md)) |

To pick up an earlier orchestrator session in a new workspace, pass its session
id: `horch fleet --resume <session-id>` (or `herdr-fleet --resume <session-id>`).
Give the flavor it ran as when it wasn't Opus: `herdr-fleet sol --resume <id>`.
The resumed orchestrator gets no briefing, since it already has one. Every fleet
orchestrator can load it on demand: type `/orchestrator` (`$orchestrator` in
Codex) to re-brief it, for example after it lands in a new workspace.

You get one orchestrator pane and nothing else. It reads the roster, breaks the
work down, and spawns exactly the workers each piece needs - then shuts them down
as they finish. No worker is started before there is a job for it.

The flavor picks who orchestrates and nothing else. All four read the same
roster and spawn the same workers, so a Codex orchestrator still reaches for
`opus` when a task wants Claude, and a Claude one still reaches for `codex-sol`.
Opus is the default because it orchestrates well at half Fable's price
($4/$20 per MTok against $8/$40).

### Top-tier sessions: the orchestrator and the creative council

Fable and Astra are reserved for the orchestrator and for 2 seats of the
creative council. `horch spawn` refuses every other worker on either tier,
whichever flavor is orchestrating. `fable-creative` starts only on Fable and
`astra-creative` only on Astra, and only when the orchestrator names them: a
router or a fallback never picks a seat. The council is for
creative and out-of-the-box work: the 2 seats and `opus-creative` each write a
design alone, and a fresh `fable-creative` combines them. The rule is matched
on the tier name rather than an exact model slug, so a version bump stays
reserved without an edit.

The one exception is the operator's own choice: `horch spawn <teammate>
--model fable` (or `--model claude-fable-5-2`) starts any Claude teammate on
Fable for that one spawn. The orchestrator passes `--model fable` only when
the operator asks for it, and says so in its spawn report. The gate never
swaps in a fallback for a chosen model, and a resume starts the same model
again. A teammate file, a fallback, a router or planner choice and a
competition still cannot reach a reserved tier. A Claude model on a Codex
teammate is refused: pick a Claude teammate.

`game-design-juicer` is a third Fable seat, by the operator's exception
(`SEATS_WITH_FALLBACKS`). It starts only when named, like the council seats,
but it names `opus` as its fallback: when Fable's own window is used up and
Opus still has room, it runs on Opus at the same high effort. A pool-wide
Claude limit blocks both.

Every other briefing is written for an Opus or Codex-Sol reader: the
orchestrator does the reasoning that needs its tier, writes the result to a
file, and hands the execution down. The seats are a list in the code
(`TOP_TIER_SEATS`). `horch teammates --check` fails any other offered teammate
on a reserved tier, a seat off its own tier or with fallbacks, and any fallback
that names a seat, so the rule cannot be broken by adding a file.

Every command needs its chosen pane host already running: open the Herdr desktop
app (for `hc`), or launch `herdr` / run `herdr server` headless (for `herdr`).

`horch orchestration` is the simpler alternative: a fixed 5-pane workspace with
no ledger and no dynamic spawning.

### How the panes talk

There is no AI-to-AI protocol here. A message is literally typed into the target
pane's terminal and submitted, as if you switched panes and typed it by hand.
Every mail line shows its mail id: `[<role> #<id>] <KEYWORD>: <text>`. A
redelivery repeats the id. A tell without `--answers` closes no question.

| command                            | who runs it  | what it does                          |
|------------------------------------|--------------|---------------------------------------|
| `horch tell <role> "<message>"`    | anyone       | Type a message into another pane      |
| `horch tell <role> --answers <id> "<text>"` | orchestrator | Answer 1 open question `#<id>`; the worker sees `[orchestrator re #<id>] <text>` |
| `horch inbox`                      | anyone       | List roles; the orchestrator's pane prints and acknowledges pending worker messages, a worker its own mail |
| `horch peek <role> --lines 20`      | anyone       | Read the recent output of a registered worker |
| `horch ledger task "<title>" --persona <p>` | orchestrator | Queue a one-off task; prints the spawn line |
| `horch spawn <teammate> [--run <slug>]` | orchestrator | New pane, new agent session; it claims its task |
| `horch spawn --resume <id>`        | orchestrator | New pane, resuming an old session     |
| `horch sessions`                   | orchestrator | Read the session records              |
| `horch layout`                     | orchestrator | Report the grid of every tab          |
| `horch tile`                       | orchestrator | Rearrange every pane into the grid    |
| `horch balance`                    | orchestrator | Make every worker column the same width |
| `horch ledger progress "<update>"` | worker       | Record progress (`horch note` is the same command) |
| `horch rules <command>`            | anyone       | Keep, test and deliver [language rules](#language-rules) (`add`, `list`, `show`, `match`, `archive`, `restore`, `remove`, `pending`, `approve`, `decline`) |
| `horch hook list [--teammate <name>]` | anyone     | Print the hooks: the checks that run before or after an action of a worker (`--runs` counts the past runs) |
| `horch hook off <id>` / `horch hook on <id>` | orchestrator | Turn a hook off or on, also in the panes that run now |
| `horch workflow <list\|search\|show\|check\|plan>` | anyone      | Find, read, check and plan the [workflows](#workflows) |
| `horch ledger gate <ask\|answer> T-<n>` | orchestrator | Ask and answer a gate with a default answer |
| `horch note --fact "<fact>"`       | anyone       | Share one project fact with later worker briefs and claims |
| `horch ledger done "<summary>"`    | worker       | Record a summary, report, close its pane (`horch done` is the same command) |

`horch tile` puts every pane where it belongs: the orchestrator alone in its tab,
and the workers in tabs named `workers 1`, `workers 2` and so on. Each worker tab
holds up to 6 workers in 2 rows and 3 columns, and fills a column top then bottom
before it opens the next one (in the Herdr app, it opens the 3 columns first). A new worker tab does not change the tab that you
look at, and tabs that you make yourself stay as they are. `horch spawn`
and `horch done` run it themselves, so the grid lays itself out after every spawn
and every worker that finishes, and neither you nor the orchestrator ever chooses
a pane or a direction; `horch tile --plan` shows what it would move without
moving anything, and `HORCH_TILE=0` (or `horch spawn --no-tile`) switches the
automatic part off.

Panes are moved, never recreated: `herdr pane move` keeps the pane id and the
process, so an agent mid-task is only resized. Tiling also evens the columns out,
which is what `horch balance` does on its own - needed by hand only after you
drag a border yourself when the automatic tiling is off. It is not cosmetic: a
split halves its parent while a departing worker hands its width to one
neighbour, so left alone the two rows stop agreeing on where the columns are.

### Teammates

Every agent this fleet launches is described by one markdown file in
[`teammates/`](teammates/). The file carries the launch settings in its
frontmatter - agent, model, effort, permission mode, tools - and its body is the
prompt. **Adding a file adds someone the orchestrator can pick**; there is no
registry to update.

| teammate               | agent  | model  | effort | for                                          |
|------------------------|--------|--------|--------|----------------------------------------------|
| `product-lead`         | Claude | Opus   | high   | Scope, priorities, acceptance criteria       |
| `researcher`           | Claude | Opus   | medium | R&D; investigating unfamiliar code and prior art |
| `staff-engineer`       | Claude | Opus   | high   | Deep implementation plans a junior can execute |
| `designer`             | Claude | Opus   | medium | UX flows, states, copy, accessibility        |
| `architect-reviewer`   | Claude | Opus   | high   | Boundaries, contracts, coupling. Read-only   |
| `frontend-developer`   | Claude | Opus   | medium | UI work, with a real browser to check it in  |
| `backend-developer`    | Claude | Opus   | medium | JS/TS, Python, Go, C#, Rust services and APIs |
| `qa-engineer`          | Claude | Sonnet | high   | Tests, e2e harnesses, bug reproduction       |
| `codex-reviewer`       | Codex  | Sol    | high   | Cross-vendor review of Claude-built changes  |
| `architect-reviewer-light` | Claude | Opus | medium | Code-sweep rounds 2 and 3 only. Read-only    |
| `root-cause-auditor`   | Claude | Opus   | high   | Finds code patched around a stale comment or core flaw; fixes the root cause when told |
| `debugger`             | Claude | Opus   | high   | Debugs 1 failure with an unknown cause; workers reach it with `horch ledger debug` |
| `refactor-guru`        | Claude | Opus   | high   | Safe refactoring: maps every use case, pins behavior with tests, breaks dependencies, swaps the code |
| `codex-reviewer-light` | Codex  | Terra  | medium | Code-sweep rounds 2 and 3 only               |
| `sonnet-sketch`        | Claude | Sonnet | low    | Drafts, brainstorms, boilerplate, one-file edits |
| `sonnet-feature`       | Claude | Sonnet | medium | Standard features against a clear spec       |
| `sonnet-bugfix`        | Claude | Sonnet | high   | Localized bugs with repro steps, edge-case hardening |
| `sonnet-sweep`         | Claude | Sonnet | max    | Long mechanical multi-file sweeps, exact spec only |
| `opus-architect`       | Claude | Opus   | low    | Fast architecture critique, API/schema design, triage |
| `opus-domain`          | Claude | Opus   | medium | Intricate algorithms, domain logic, brownfield features |
| `opus-hardening`       | Claude | Opus   | high   | Races, leaks, security review, fuzz harnesses |
| `opus-verify`          | Claude | Opus   | max    | Unattended formal proofs, compiler passes, sandboxed pentest |
| `fable-creative`       | Claude | Fable  | high   | Creative council seat; also combines the designs |
| `astra-creative`       | Codex  | Astra  | high   | Creative council seat |
| `opus-creative`        | Claude | Opus   | high   | Creative council seat |
| `game-design-juicer`   | Claude | Fable (Opus fallback) | high | Studies a game or design doc; proposes balanced juice |
| `game-design-incremental-specialist` | Claude | Opus | high | Incremental and idle game math: designs, proves and rebalances progression; says "not ready" when the proof fails |
| `addictive-game-design-reviewer` | Claude | Opus | high | Reviews a built incremental game's source; ranks what to rebalance, redo, add or remove |
| `evidence-researcher` `research-writer` `citation-verifier` `research-reviewer` `experiment-runner` | Claude | Sonnet | medium | Research questions with the workflow `wf-research`: evidence, draft, claim check, peer review, experiments |
| `sonnet` `opus` `codex-sol` | | | medium | Generic fallbacks |
| `codex-terra` `codex-luna` | Codex | Terra / Luna | low | Cheap generics: grunt work, mechanical runs |
| `opencode-ultra` `opencode-pickle` `opencode-lightning` | OpenCode | free tier | - | Free workers, for public/OSS work |
| `pi`                   | Pi     | configured local or remote model | low | For confidential work, use only the model marked `"locality": "local"` in Pi's `horch teammates --matrix --json` row. Ask the operator if locality is remote or unknown. |
| `prime`                | Prime Agent | Opus 5.5 | medium | One persistent Python kernel; long, exploratory runs |
| `spec-writer`          | Antigravity | Neon | medium | Rough idea to a spec with test seams; falls back to Opus |
| `ticket-writer`        | Antigravity | Neon | medium | Resolved spec to 1 ticket file each plus `MAP.md`; falls back to Opus |
| `antigravity`          | Antigravity | Gemini 3.8 Flash | medium | General implementation work |

Why each runs at that level is in [Models and effort](#models-and-effort)
below.

### From a rough idea to tickets

Give the orchestrator a rough idea. It writes a short PRD, asks you 1
decision at a time, and saves the PRD and a brief in `ai_docs/plans/<slug>/`.
Work with a clear need, such as a defect, gets a brief and no PRD. Then the
orchestrator runs 2 Neon workers before any build work:

1. `spec-writer` reads the brief and its PRD (a `horch ledger task`) and writes
   `ai_docs/plans/<slug>/spec.md`: user stories, test seams, implementation and
   testing decisions, and open questions with a recommendation each.
2. The orchestrator answers the open questions it can, and asks you only the
   ones that are yours.
3. A new `ticket-writer` writes 1 file per ticket into
   `ai_docs/plans/<slug>/tickets/`, plus `MAP.md`: every ticket's blockers, the
   waves that can run in parallel, and the critical path. Each ticket starts
   with the field block of `docs/specs/ticket-format.md`.
4. The orchestrator checks the map with `horch ledger add-map --dry-run`,
   then makes the run and queues it with `horch ledger add-map`. The ledger
   starts each ticket when its blockers are done.

You review the spec, and then `MAP.md`, on a local web page. The
orchestrator prints a command for you to run:

```sh
horch review ai_docs/plans/<slug>/spec.md    # opens http://127.0.0.1:<port>/
horch review ai_docs/plans/<slug>/tickets/MAP.md --no-open --port 8765
```

The page walks you through the steps of the walkthrough that the writer
saves beside the file (`<slug>.walk.yaml`; `horch review check <file>`
validates it), or through each `## ` section when there is none. Your notes
go to `ai_docs/plans/<slug>/review-<spec|map>-<n>.md`, and their `Result:`
line (approved, annotated or dismissed) tells the orchestrator what to do
next. The page listens on `127.0.0.1` only. Its link opens it for writing
1 time. A page that you reload only reads: run the same command again.

Both writers report only file paths, and only once the file is complete. They
run on the `google` pool, which horch reads with `agy -p /usage` (no model
turn). When the Gemini bucket is empty, `agy` is not installed or has no
login, or `agy models` does not list the model id, `horch spawn` runs the same persona on
Opus and prints `SUBSTITUTED:`. Install `agy` with
`curl -fsSL https://antigravity.google/cli/install.sh | bash`; `horch doctor`
prints that line when it is missing.

The two orchestrators are teammate files too, and not offered in the roster:
`orchestrator` (Claude; Opus or Fable) and `orchestrator-codex` (Codex; Astra
or Sol). The fleet flavor picks the file and passes the model. They share one
briefing in `teammates/_base/fleet-orchestrator.md`, and each file holds only
the paragraph about writing for the workers below it.

The last row are the *generic fallbacks*, used when no specialist matches. The
two prompts the `orchestration` recipe uses are teammate files as well.

### Starting agents clean

A fresh `claude` inherits every globally-enabled plugin, skill and MCP server.
For a worker with one narrow job that is context bloat, and it is where a
persona gets quietly overruled - an installed skill arrives as an instruction
and beats prompt text.

The principle is subtractive and narrow: **keep the operator's `settings.json`**
(it is already tuned for token economy - `disableWorkflows`,
`disableBundledSkills`, the status line) and switch off only the two things a
fleet worker has no use for.

| field | what it does | how |
|---|---|---|
| `inherit_plugins: false` | switches the operator's globally-enabled plugins off, by name, for this session | `--settings '{"enabledPlugins":{...:false}}'` - merges per key, touches nothing else |
| `mcp_servers: {}` | exactly zero MCP servers | `--mcp-config '{"mcpServers":{}}' --strict-mcp-config` |
| `disable_skills: true` | no slash commands at all - including the built-in `/context` and `/config`, so nothing shipped uses it | `--disable-slash-commands` |

Bundled teammates now use a repo-owned skill catalog instead of machine-local
plugin paths. Each launch gets a small skills-only plugin; bundled Claude skills
and Workflows are disabled by default for these launches. Custom `plugin_dirs`
remain supported. Permission denials, provider settings and the status line are
preserved. See [phase skills and context measurement](docs/phase-skills.md).

`setting_sources: []` (`--setting-sources ""`) also exists, and is the blunt
instrument: it drops the operator's tuning along with the plugins and usually
costs more context than it saves. `horch` keeps the status line alive through it
regardless, since a pane without one is blind on context and cost.

### No fleet pane spawns subagents

A pane that starts its own subagent hides that work from the ledger and from
the grid, and it takes a decision - how to split the work - that belongs to the
orchestrator. A worker that needs more hands sends `QUESTION:` to the
orchestrator instead, and the orchestrator spawns a real pane. The briefings in
`teammates/_base/` say so in prose; prose alone did not hold, so each harness
now carries the rule as a switch.

| harness | feature | switch | where it lives |
|---|---|---|---|
| Claude 2.1.278 | the `Agent` tool | `--disallowedTools Agent` | `disallowed_tools: [Agent]` on every Claude fleet teammate except the 2 `orchestration-*` recipe files |
| Codex 0.155.1 | feature `multi_agent`, on by default | `-c features.multi_agent=false` | `args:` on every Codex teammate |
| OpenCode 1.18.2 | subagents `explore` and `general`, via the `task` tool | config-file key only | not applied - `horch` forwards no OpenCode config file |
| pi | none - its tools are `bash`, `edit`, `read`, `write` | n/a | n/a |
| Prime | unverified, not installed on this machine | unknown | not applied |

On Claude the flag removes the tool from the session's tool set rather than
prompting for it, and `Agent` is the only subagent tool name on that version -
`Task` does not exist. `horch teammates --check` fails any `agent: claude`
teammate that the orchestrator can spawn, or the orchestrator itself, if the
deny is missing; `allow_subagents: true` waives that check for one teammate and
nothing shipped sets it.

#### Booting without external plugins

A fleet boots from this repository alone. The orchestrator briefing, the worker
briefing and the orchestration playbook all ship here: the two briefings in
[`teammates/_base/`](teammates/), the playbook as the bundled
[`orchestrate`](skills/orchestrate/SKILL.md) skill, attached to
`orchestrator` and `orchestrator-codex` by name. Both also carry
[`make-videos`](skills/make-videos/SKILL.md), which turns a game's git history
into a devblog video series. No `~/.claude/skills` entry
and no plugin is required or consulted at boot, and an installed `horch` works
with no checkout because both are compiled in.

That matters because a stale copy of a briefing is worse than none. The
`herdr-orchestrator` and `herdr-worker` skills describe an older `horch` -
`horch status`, `horch board`, `horch retire`, a `--brief` flag, a `--effort`
flag - none of which this CLI has. Their descriptions trigger on "herdr",
"horch" and "orchestrator", so a pane loads one and then runs a command that
does not exist.

The operator may delete the `herdr-orchestrator` and `herdr-worker` symlinks
from `~/.claude/skills`. If they stay, every Claude teammate switches them off
by name with `disabled_skills`, which becomes a `skillOverrides: off` entry in
the settings overlay. This hides a `~/.claude/skills` entry (verified against
Claude Code 2.1.278). On 2.1.289 it does not hide a plugin skill: horch
switches a plugin off with `enabledPlugins` (`inherit_plugins: false`) or loads
a filtered copy (`plugin_skills`). `opus` and `sonnet` also
name the `herdr` plugin's own copies, `herdr:herdr-orchestrator` and
`herdr:herdr-worker`, because unlike the orchestrator and the eight Claude
specialists they do not set `inherit_plugins: false`. The orchestrator briefing
carries the same instruction in prose, for a pane whose settings horch does not
control.

### Skills for each phase

```sh
horch skills --phase research --json
horch ledger task "Investigate the migration" --persona codex-sol
horch spawn codex-sol --phase research
horch ledger task "Implement the accepted plan" --persona sonnet
horch spawn sonnet --phase implementation
horch spawn --resume RECORD_ID --phase validation
```

Research, plan, implementation and validation select portable native skill
catalogs on every harness that can expose skills (Antigravity cannot; see
`horch agent-list`). Role defaults and explicit `skills` live in
teammate YAML; resumes preserve the phase. Full workflows load on demand.
See [the phase catalog, adapters and context measurements](docs/phase-skills.md).

**Expected skills.** A teammate's own `skills:` are the ones it is expected to
use, and its briefing says so:
- each expected skill is named with its description, so the worker knows when
  its step has come;
- the rest of the phase catalog is listed by name only.

**Plugin skills.** `plugin_skills` does the same for a Claude plugin:

```yaml
plugin_skills:
  code: [review-git-changes]
```

- The named skills join the briefing with their descriptions.
- Every other skill in that plugin is switched off for the session.
- A plugin that ships twenty skills exposes only the ones this role should
  use.
- The plugin is found in `plugin_dirs` first, then in the operator's
  installed plugins. An installed plugin stays enabled even under
  `inherit_plugins: false`.

`horch cost` then reports which expected skills each worker actually loaded.

#### Apple's Xcode skills

Xcode 27 ships 7 Apple skills. They belong to Apple, so they cannot ship
in this repo. Each Mac exports its own copy:

```sh
xcrun agent skills export --output-dir ~/.agents/skills
```

- Apple's documentation does not describe this command. The syntax comes
  from third-party Xcode 27 guides. Check it with
  `xcrun agent skills export --help`.
- The command needs Xcode 27 or later as the selected toolchain
  (`xcode-select -p`).
- Add `--replace-existing` to refresh the copy after an Xcode update.

`swift-developer` and `apple-platform-developer` name 2 of the skills
under `operator_skills:`: `swiftui-whats-new-27` and `test-modernizer`.

- On a Mac with the export, the launch copies them into the skill
  bundle, and the briefing lists them as expected skills.
- On a host without the export, `horch teammates --check` prints a
  `warning:` and passes. The launch skips the skill, and the briefing tells
  the worker to ask you for the export.
- `device-interaction` stays out: it is a subagent skill.
- A skill that changed between spawn and launch fails the launch: "the
  skills changed since <id> was spawned ... Spawn the worker again". Run
  `horch spawn` again after you refresh the export.
- See [the operator_skills field](docs/recipes/add-teammate.md).

#### App Store Connect key for app-release-preparer

`app-release-preparer` archives, exports and audits review readiness. It
never uploads and never submits. When the export is ready, it writes the
exact upload command, and you run it.

3 lines hold the release safety:

1. **The OS sandbox.** The teammate's `sandbox:` block runs every Bash
   command, and every process it starts, under Claude Code's sandbox
   (Seatbelt on macOS, bubblewrap on Linux). `sh -c` and `unset` do not
   change it. horch refuses to launch the pane on a host that cannot
   sandbox, and Claude Code exits rather than run a command unsandboxed.
   Inside the sandbox:
   - Reads in your home directory are blocked, for Bash and for the Read
     tool. Only the project, Xcode's directories under `~/Library` and
     `~/.config/horch/asc/` are readable. `~/.asc`, `~/.config`,
     `~/Library/Keychains` and altool's `private_keys` directories are
     blocked by name too. Your login keychain is not in the keychain
     search list, so asc cannot use the profiles stored there.
   - asc's credential variables (`ASC_KEY_ID`, `ASC_PRIVATE_KEY`,
     `ASC_PRIVATE_KEY_PATH` and the others) are unset before each command,
     so a key in your shell does not reach asc.
   - The network reaches `api.appstoreconnect.apple.com` only. Build
     uploads, `xcrun altool`, `notarytool` and `-allowProvisioningUpdates`
     need other hosts, so they fail.
   - A command cannot retry outside the sandbox, and a project's
     `.claude/settings.json` cannot widen it.
2. **The key's role.** The sandbox keeps every other key out of reach. It
   cannot limit what the configured key does at the allowed API host: a
   submit or a price change is 1 API call there. So the key's role must
   not allow those calls.
3. **The deny list** in the teammate file blocks the asc commands that
   submit, publish, change prices or upload. A Bash pattern alone can be
   bypassed, so this is the last line.

Set up the key:

1. Create a team API key in App Store Connect, under Users and Access >
   Integrations > App Store Connect API. Give it a role that cannot submit
   apps or edit pricing and availability.
   - Apple offers these roles for an API key: Admin, App Manager,
     Developer, Marketing, Sales, Finance and Customer Support.
   - Admin and App Manager can submit apps. Admin, App Manager and
     Marketing can edit pricing and availability.
   - Use **Developer**. It cannot submit apps or edit pricing
     ([Apple: role permissions](https://developer.apple.com/support/roles/)).
2. Download the `.p8` file. Apple lets you download it 1 time only. Keep
   it in `~/.config/horch/asc/`, with mode 600. The sandbox can read the
   key only there:

   ```sh
   mkdir -p ~/.config/horch/asc
   mv ~/Downloads/AuthKey_<KEY_ID>.p8 ~/.config/horch/asc/
   chmod 600 ~/.config/horch/asc/AuthKey_<KEY_ID>.p8
   ```

3. Write `~/.config/horch/asc/config.json` with 1 entry under `keys`.
   `private_key_path` must be absolute. Replace each `<...>` with your
   value:

   ```json
   {
     "default_key_name": "horch-release",
     "keys": [
       {
         "name": "horch-release",
         "key_id": "<KEY_ID>",
         "issuer_id": "<ISSUER_ID>",
         "private_key_path": "/Users/<you>/.config/horch/asc/AuthKey_<KEY_ID>.p8"
       }
     ]
   }
   ```

4. Check it the way the pane sees it:

   ```sh
   ASC_CONFIG_PATH=~/.config/horch/asc/config.json ASC_BYPASS_KEYCHAIN=1 asc auth status
   ```

   The output must show `horch-release` as the default key. Add
   `--validate` to test the key against Apple.

The teammate sets `ASC_CONFIG_PATH` to that file and `ASC_BYPASS_KEYCHAIN=1`.
These variables only choose asc's defaults. The sandbox is what keeps
`./.asc/config.json`, `~/.asc/config.json`, your keychain and every other
key file out of reach. The config file holds the path to the key, never
the key.

What the sandbox does not cover:

- **Code signing.** The login keychain is outside the sandbox, so
  `xcodebuild archive` cannot sign with an identity stored there. Either
  put the distribution identity in a separate keychain under
  `~/.config/horch/asc/` and add it to your keychain search list (not yet
  tested with horch), or run the signed archive and export yourself.
- **Swift packages.** Package hosts are outside the network list. Resolve
  packages before the assignment, or add their hosts to the teammate's
  `allowedDomains`.
- **Tools outside the sandbox.** The Edit and Write tools, hooks and the
  status line run with your access. The teammate loads no MCP servers and
  has no WebFetch or WebSearch.
- The sandbox needs Claude Code 2.1.285 or later.

Until the config file and the `.p8` file exist, the teammate reports
`BLOCKED:` with the missing path and does no release work.

### Six harnesses, one roster

A teammate's `agent:` picks which CLI its pane runs. They differ in almost
everything - how a prompt is passed, whether horch can name the session before
launch, what "run unattended" means - so `crates/horch-core/src/harness/` has
one adapter per agent, and `Capabilities` answers the rest rather than
`if agent == ...` scattered through the code.

| agent | prompt | model | effort | session |
|---|---|---|---|---|
| `claude`   | trailing positional | `--model` alias | `--effort` | horch mints `--session-id` |
| `codex`    | trailing positional | `-c model="..."` | `-c model_reasoning_effort` | harvested from rollout files |
| `opencode` | `--prompt` flag | `--model provider/model` | build agent `variant` via `OPENCODE_CONFIG_CONTENT` | harvested from `opencode session list --format json` |
| `pi`       | after `--` | `--model provider/id` | `--thinking` | horch mints `--session-id` |
| `prime`    | after `--` | `--model provider/id` | `--thinking` | horch owns the `--session-dir` and reads it back |
| `antigravity` | `--prompt-interactive` flag | `--model <slug>` | `--effort` (`low` `medium` `high`) | harvested from `~/.gemini/antigravity-cli/cache/last_conversations.json` |

Two of those need more than flags:

**OpenCode** needs `--auto`, or a worker stops at the first permission prompt in
a pane nobody is watching. `permission_mode: plan` has no OpenCode equivalent at
all, so it is refused rather than quietly downgraded.

**Prime Agent supervises its own sessions.** Its background daemon outlives the
CLI. herdr already treats a pane as an agent's lifetime, so left alone
`horch done` would close the pane and leave the daemon running - one per spawn,
forever. Every Prime pane therefore gets its own launch dir and its own
`--daemon-socket` in it, `<state>/prime/<id>/prime-agent-<uid>/d.sock`, and
horch stops exactly that daemon when the CLI exits. A bare `prime-agent shutdown`
is not usable here: it stops every agent on the machine, including other panes
in the same fleet. Prime 0.10.0 (the Rust build) scans only
`$TMPDIR/prime-agent-<uid>/`, so horch runs `TMPDIR=<launch>/ prime-agent
shutdown --force --json`, which reaches this pane's daemon alone. Prime 0.10.0
reports the pane's agent state to herdr itself, and it refuses `--no-extensions`
and the tool selection flags, so horch does not pass them and a Prime teammate
sets no `tools:`.

pi and Prime have no approval gate at all - their tools simply run, which is what
makes them usable unattended. `permission_mode` is refused on both, because
setting it would imply a restraint that does not exist.

### Models and effort

Every teammate states its model and effort in its file, and `horch teammates
--check` validates the effort against what that agent's CLI takes:

| agent | model | effort levels | notes |
|---|---|---|---|
| `claude` | alias: `fable` `opus` `sonnet` `haiku`, or a `claude-*` id | `low` `medium` `high` `xhigh` `max` | Not on a pinned `claude-haiku-4-*` id: Haiku 4 has no effort setting |
| `codex` | family alias: `sol` `terra` `luna` `astra`, or a pinned `gpt-*` slug | `none` `low` `medium` `high` `xhigh` `max` | Required on an offered teammate. Never `minimal` (API error) or `ultra` (multiplies spend) |
| `opencode` | `provider/model` | the model's variants | The free `opencode/*` models have none, so no effort |
| `pi` `prime` | `provider/id` | `off` `minimal` `low` `medium` `high` `xhigh` `max` | |

Effort follows the role, as in
[ImCesar/cezaar#40](https://github.com/ImCesar/cezaar/issues/40):
- builders run at medium, because the thinking belongs in their brief;
- reviewers and planners run at high, because a missed finding costs a whole
  review round;
- the orchestrator runs at medium.

`horch spawn <teammate> --effort <level>` overrides the level for one spawn,
and the ledger records the level each session actually ran at.
`--model <model>` overrides the model the same way, checked against the
teammate's agent. Levels are not
comparable across vendors: codex "high" is not claude "high".

**Where effort gets overridden behind your back:**
- **Claude:** resolves `CLAUDE_CODE_EFFORT_LEVEL` > `--effort` > settings >
  the model default. That env var, set in your shell or in the `env` block of
  `~/.claude/settings.json`, therefore overrides every pane at once, and
  `maxEffortLevel` caps them all.
- **Codex:** a pane with no effort takes `model_reasoning_effort` from
  `~/.codex/config.toml`.
- **`horch doctor` warns about all of these.**

**Pinning what an alias means:** set `ANTHROPIC_DEFAULT_OPUS_MODEL` (and the
`_SONNET_` and `_HAIKU_` variants) to pin what a Claude alias resolves to
without editing any teammate. When an alias moves to a new model, re-check
the effort levels too; the tune-fleet skill walks through it.

`horch teammates --matrix` prints the whole roster as a tuning table:
harness, model, effective effort, phase, expected skills and price.

### Measuring a run

```bash
horch cost                              # 30d, 7d and 24h reports to ai_docs/reports/cost/
horch cost --text                       # the same, with the tables printed
horch cost --dir /tmp/cost              # the 3 files somewhere else
horch cost --since 2026-09-24           # 1 report of the calls since then, on stdout
horch cost --reprice sonnet             # what-if: the same tokens on Sonnet
horch cost --session claude:<id>        # add a session outside the ledger
```

`horch cost` is informational: spend telemetry to see where tokens go; not
an input to routing, model or teammate choice. Nothing in its output
recommends anything.

With no filter it writes 3 reports, for the 30 days, 7 days and 24 hours
that end now, as `<YYYY_MM_DD_HHMMSS>_30d.json`, `_7d.json` and `_24h.json`
(the local start time of the run) in `<project>/ai_docs/reports/cost/`, and
prints a JSON summary: `generated_at`, `project`, `files`, and each window's
sessions, calls, tokens, cost and unpriced sessions. A window counts each
call by its own time, so a long session that started before the window shows
only its calls inside it. Each file holds the window's tables (per tier,
workers only; the orchestrator; per teammate, with means per session), the
skill use per teammate, and what could not be priced.

With `--since`, `--record` or `--session` it prints 1 report (JSON, or the
tables with `--text`) and writes a `<prefix>_custom.json` file only with
`--dir`. `--since` counts calls by their own time too, as `horch usage
--since` does. `--json` is still accepted; JSON is the default.

`horch cost` reads each worker's transcript by the session id the ledger
already holds, so attribution is exact, never a guess from timestamps:
- Claude: `~/.claude/projects/*/<id>.jsonl`;
- Codex: rollout files;
- pi and Prime: session JSONL files.

It prices the tokens with a dated per-MTok table; `--pricing <file.json>`
overrides any row. It reports:
- **each worker's cost**;
- **roll-ups** per tier, teammate, role family and harness, with means per
  session;
- **a skills table**: per teammate, how many sessions loaded each expected
  skill, and which other skills they loaded.

**Never counted as $0:** sessions without a transcript, OpenCode sessions on
a machine without `sqlite3`, and models the table does not know. These are
listed separately instead.

`horch cost` now reads through the same readers as the telemetry space, so its
numbers changed (2026-09-28): Codex counts each response's
`token_usage_record`, including the final one the old running total missed;
Claude counts subagent transcripts under `<id>/subagents/`; OpenCode is read
from `opencode.db` with the `sqlite3` CLI.

### The telemetry space and usage limits

One collector per machine reads every ledger under the state root, every
harness's transcripts, and each harness's own usage limits, and writes
files that everything else reads
(`docs/specs/telemetry.md`). The collector also serves a web page on this
machine, `http://127.0.0.1:<port>/` (`docs/specs/telemetry-ui.md`):

```bash
horch telemetry                 # the collector, its web server and an 8-line status block in a terminal pane; Ctrl-C stops it
                                # while a collector is live: prints "telemetry collector is live (pid <n>): <url>" and exits 0
horch telemetry ensure          # start it in its own herdr workspace, never focused, and print the URL (horch fleet does this)
horch telemetry url             # print the URL of the live page; exit 1 when no collector serves it
horch telemetry open            # open the page in the browser for writing; start the collector first when none is live
horch usage --by plan --window 7d   # where the tokens went, every project
horch agent-list                # every harness: binary, version, efforts, models, pool state
horch quota --refresh           # the pools: claude, codex, opencode-zen, google, local
horch route researcher          # what spawn would do right now: spawn, substitute, or refuse
horch fleet auto                # Opus or Sol, whichever pool can serve it
```

Every pane is a ledger record, the orchestrator included, so its spend is
counted. `horch spawn` checks the teammate's usage pool first. When the pool
is exhausted, it runs the teammate on its first usable `fallbacks:` entry
(the persona, phase and skills stay) and prints `SUBSTITUTED:`. With no usable
fallback it prints `REFUSED:` and exits 3. `--exact` never substitutes,
`--force` never refuses, and `HORCH_BALANCE=advise|off` (or `balance_mode` in
`<state root>/policy.json`) softens the gate. No automatic choice ever picks
a free `opencode-*` teammate. The quota probes use each harness's own client
(`get_usage`, `account/rateLimits/read`); horch never holds a credential.

`horch fleet` prints `telemetry: http://127.0.0.1:<port>/` when it starts.
The page has 11 views (Overview, Journal, Agents, Runs, Pools,
Teammates, Sessions, Explore, System, Skill Graph, Workflows), a time brush, filters that live in the URL, and live
updates. The Agents view lists every live pane under Needs input, Working,
Idle or Finished. Click the pane id of a row and Herdr focuses that pane;
then switch to your terminal window, because Herdr cannot raise it. A pane
in another Herdr session than the collector's gets no button. The
port is the last one used, else the first free one in 4690 to 4699, else
any free port.

**Manual overrides.** When a probe reads a pool wrong, or cannot read it,
set the use yourself, from the Pools view or the CLI:

```bash
horch quota set claude --window 7d --used 85% --note "settings page shows 85%"
horch quota set codex --state exhausted --pin    # force the pool state: ok, tight or exhausted
horch quota clear codex --state                  # remove the forced state only
horch quota clear claude                         # remove every override of the pool
```

`--used` takes a percentage (`85%`) or a fraction (`0.85`). An override
holds until a newer probe reads the pool, or until `--resets <rfc3339>`;
`--pin` keeps it until you clear it. `horch quota`, `horch route`, the
spawn gate and the page all read the same merged state, and mark an
overridden value `(manual)`. Workers never run `horch quota set` or
`horch quota clear`.

**Local only.** The server listens on `127.0.0.1` only, with no TLS and no
sign-in. It answers only a request whose `Host` is `127.0.0.1:<port>` or
`localhost:<port>`. A `POST` also needs a matching `Origin` and a write
token. The page gets the token only from the link that `horch telemetry
open` opens, and that link works 1 time. A page that you open in another
way, or reload, only reads. No other site can show the page in a frame, and
the server sends no CORS header.

**Files** under `<state root>/telemetry/`, each mode `0600`:

| file | holds | kept |
|---|---|---|
| `server.json` | the URL, port and pid of the live server | removed when the collector exits |
| `invocations-YYYY-MM.jsonl` | 1 line per launch attempt of `horch spawn` and `horch fleet`: spawned, substituted, refused or launch failed | 400 days |
| `invocations-backfill.json` | the one-time backfill from ledger records, and the date since which refusals and launch failures are complete | |
| `quota-history-YYYY-MM.jsonl` | 1 line per change of a pool window or state, and per manual action | 400 days |
| `quota-overrides.json` | the active manual overrides | until cleared or expired |

No file holds the write token. The collector gives `horch telemetry open` a key
through the Unix socket `<state root>-broker/page-key.sock`, which a sandboxed
Claude worker and a Codex worker cannot open. On Windows the page only reads:
set an override with `horch quota set`.

The collector deletes a month file at start when the whole month is older
than 400 days.

**Known limits:**

- A collector with no terminal (its output is not a TTY) starts a refresh
  at its next tick, not at once.
- At most 16 pages can stream live updates at once. The server answers a
  17th with 503.
- A page only reads after a reload or a restart of the collector. Run
  `horch telemetry open` before you set or clear an override from it.
- The session records table scrolls sideways at a width of 1280 px.

To retune the roster from these numbers, use the `tune-fleet` skill
(`.claude/skills/tune-fleet/SKILL.md`) from a session in this repo.

### Work journal

The work journal shows 1 local day of work on this machine, for every
project: fleet runs and their tasks, standalone spawned workers, and your
own operator sessions. It lists the work in flight first.

```bash
horch journal                          # today, as Markdown on stdout
horch journal --date 2026-12-19        # another local day
horch journal --project multi-herdr    # 1 project: its path, or its folder name
horch journal --json                   # the same JSON as GET /api/journal
horch journal --watch                  # print the day again every 5 seconds until Ctrl-C
```

`horch journal` reads the task ledger, the session records and the hook
events from disk. It needs no running collector and writes no file. Days
follow your local time zone. Work that runs past midnight shows on each day
it was active.

The **Journal** view of the telemetry page shows the same day. It has
Previous, Today, Next and a date picker, follows the Project filter, and
updates live. Click a task or a session to open its session drawer. The
`horch telemetry` status block has 1 line `in flight   <n> tasks, <m> operator`.

**Journal hooks.** Live detail (the last tool, the time of the last hook, the last
prompt) comes from harness hooks. A hook runs `horch hook record`, which appends 1
line to `<state root>/telemetry/hooks-YYYY-MM.jsonl` and always exits 0.

- A worker that horch spawns on Claude, Codex or pi reports hooks with no
  opt-in. horch adds the hooks to that launch only.
- Your own sessions show only after you opt in:

```bash
horch hooks install                    # every detected harness: claude, codex, antigravity, pi
horch hooks install --harness codex    # 1 harness, detected or not
horch hooks status                     # installed or not, for each harness (--json too)
horch hooks remove                     # remove the horch hooks (--harness to pick 1)
```

`horch hooks install` keeps every other key of each settings file, and a
second install adds nothing. `horch hooks remove` gives a file that you did
not edit its exact old bytes back (a byte-equal round trip). When you edited
the file after install, remove deletes only the horch hook entries. For pi,
install writes 1 extension file, `~/.pi/agent/extensions/horch-journal.ts`.
After install, approve the Codex hooks once with `/hooks` in Codex.

**Gaps.** These harnesses give less detail. The journal then uses the task
ledger and the session records:

- Antigravity has no per-launch hook flag. A spawned Antigravity worker
  reports hooks only after `horch hooks install`. Antigravity has no
  session-end hook, so an operator session closes after a time with no hook.
- OpenCode and Prime have no hooks. Their entries show no last tool and no
  last hook time.
- A Codex worker on Windows gets no hooks.

**No OTel change.** horch never adds, changes or removes an OpenTelemetry
setting of any harness. Tokens and cost still come from the transcripts.

**Summaries.** A fleet task shows its `horch done` summary. When an operator
session ends, the collector asks `claude -p --model haiku` for a 1-line
summary. The call uses your claude.ai subscription login and removes
`ANTHROPIC_API_KEY` from its environment. Until the summary is there, or
when the call fails, the entry shows its first prompt.

**Files** under `<state root>/telemetry/`, each mode `0600` and kept 400
days: `hooks-YYYY-MM.jsonl` (the hook events) and
`journal-summaries-YYYY-MM.jsonl` (the operator session summaries).

### Context watch

Every fleet session is compacted, or replaced by a fresh session, at a
stopping point it chooses, after it writes a handoff, and before its harness
compacts it by itself:

```bash
horch context [--over] [--windows]   # each live session: context, native trigger, threshold, state
horch compact sonnet-1 --request     # ask a worker to write its handoff and report COMPACT-READY
horch compact sonnet-1               # then compact it in place (Claude, Codex); a detached job
```

The watch threshold is `min(300,000, 0.8 x the harness's own auto-compact
trigger)`, so it always fires before the harness compacts. A worker's own
`horch note` also prints a warning when it is over. The handoff goes to
`ai_docs/handoffs/<role>-whats-next.md`.

Your settings win: where your own config sets a native window
(`CLAUDE_CODE_AUTO_COMPACT_WINDOW` in `~/.claude/settings.json`,
`model_auto_compact_token_limit` in `~/.codex/config.toml`), horch applies
nothing and never edits the file. The fleet values in
`teammates/_base/context-windows.md` apply only where you set none;
`horch context --windows` shows which one each teammate gets. The spec is
[docs/specs/context-policy.md](docs/specs/context-policy.md); the live check
is `scripts/live/context.sh`.

### Free models are paid for with your prompts

The `opencode-*` tiers cost nothing because the provider trains on what it is
sent. That is a fine trade for public and open-source work and a bad one for
anything else, so it is written down in two places rather than assumed:

- their `brief_description` says `TRAINS ON YOUR INPUT`, which is the line the
  **orchestrator** reads when it decides who gets a task;
- `trains_on_input: true` in the teammate file appends a block from
  `_base/fleet-worker.md` to the **worker's own** briefing, telling it to treat
  the pane as public and to report `BLOCKED` rather than read anything
  proprietary into it.

One field, one copy of the prose, and both ends of the decision covered. Set it
on any teammate whose provider trains on input; leave it off for paid, local and
self-hosted models, because a warning that appears everywhere stops being read.

### Starting codex panes clean

Every Codex launch disables startup update checks with
`-c check_for_update_on_startup=false`, selects the current fleet directory on
resume with `-c 'tui.resume_cwd="current"'`, and answers the hook trust
question with `-c hooks.state={...}`. A user hook that you approved in Codex
runs. A project or plugin hook that you did not approve is skipped with no
dialog, and the pane prints 1 line for each file. To approve a hook, start
`codex` in the folder and review it. When horch cannot list the hooks, the pane
starts with all hooks off. Codex records an approval for the text of the hook
entry and not for the script that the entry calls. An approved hook whose
script changes therefore runs with no new review, so review a script before you
approve its hook. These are per-launch settings, not edits to
your global Codex configuration. Verified with Codex CLI 0.177.3; see the
[official CLI reference](https://learn.chatgpt.com/docs/developer-commands?surface=cli)
and [configuration reference](https://learn.chatgpt.com/docs/config-file/config-reference).

The bundled Codex workers and orchestrator use `permission_mode: auto`. Every
Codex write mode (`auto`, `acceptEdits`) launches in a per-launch permissions
profile, `fleet_write`, selected with `-c default_permissions="fleet_write"`,
plus `-a never` and `--search`:

- The folder the pane starts in is writable throughout, including `.git`,
  `.codex`, `.agents` and `.aws`, so a Codex worker can commit and make
  worktrees.
- Everything outside it is read-only, `/tmp` and the system temp dir too. The
  one extra writable folder is horch's state dir, where `horch note`,
  `horch done` and `horch tell` write, and where the pane's own `TMPDIR`
  lives (`<state>/tmp/<role>`, removed when the pane exits).
- The network is on, and `--search` turns on Codex's live web search.
- A command can signal only processes in its own sandbox, that is processes
  it started (macOS Seatbelt `same-sandbox`; a PID namespace on Linux).
- `-a never`: a command the sandbox refuses fails back to the agent. Nothing
  outside the folder can be granted.

A `plan` pane stays read-only (`-c default_permissions=":read-only"`,
`-a on-request`) and defines the same profile, so `horch mode <role> write`
can switch to it. A teammate whose own args pass `-s` keeps that sandbox.
Nothing uses `--dangerously-bypass-approvals-and-sandbox` unless a teammate
asks for `bypassPermissions`. Verified with Codex CLI 0.164.0. Custom teammates can still choose
an interactive permission mode. Authentication and any required first-run
setup must already be complete before launching unattended panes.

Codex has no `--tools` or `--settings`; what it can reach outside its sandbox is
decided by execpolicy `prefix_rule`s, and it refuses any command its rules do not
name. So a codex worker needs `horch note` and `horch done` allowed, and a codex
orchestrator needs `horch spawn`, `tell`, `inbox`, `sessions`, `ledger`,
`fleet` and `layout` - different sets, and neither should get the other's.

Those rules load from `$CODEX_HOME/rules/*.rules`, and codex has no flag or
config key that points one launch at a different set. Appending to the shared
`~/.codex/rules/default.rules` would therefore grant every codex session on the
machine whatever any fleet ever needed, permanently - the file accumulates and
nothing ever prunes it.

So each codex pane gets a **private `CODEX_HOME`** instead: a directory that
symlinks every entry of the real one except `rules/`, and whose `rules/` holds
that launch's rules and nothing else. Auth, config, plugins and
`sessions/` resolve through the symlinks; the skills link points to the selected
fleet bundle. Other native skill discovery roots can still contribute skills.
Rollouts still land where the ledger's harvest looks for them. The directory
is rebuilt per launch and removed when the pane exits, so two panes in one fleet
can hold different rules and neither leaks to the other - or to the operator's
own codex sessions.

If codex creates something at the top level of that private home that was not
there at launch, the directory is kept and named rather than deleted, so state
is never silently thrown away. On Windows the rules go to the shared file
instead for custom teammates without phase skills. Phase-enabled Codex requires
WSL on Windows and fails before shared rules are written; see the compatibility
notes in [phase skills](docs/phase-skills.md).

### Session records

Every worker session is recorded in the `session_records` table of the task
ledger, so "what has been
worked on here, by which session" survives pane close and workspace restarts.
That is what lets the orchestrator resume an old session instead of starting
cold. Workers close their own pane when done, but their sessions stay resumable.

```bash
horch sessions              # readable summary, newest first
horch sessions --json       # the raw records
horch sessions --all-workspaces --live --role sonnet-2
horch ledger path                  # the task ledger that holds them
```

horch no longer writes the old per-project JSON session ledger
(`${XDG_STATE_HOME:-~/.local/state}/horch/<slugified-project-path>.json`).
It still reads one, so old sessions stay resumable, and a record that only
the file holds moves into the table at its next write. `horch ledger import`
copies every old record into the table once.

`sessions` and `context` show only the caller's workspace by default; outside a
workspace they show the project. Both support `--all-workspaces`, `--live` and
`--role`. A live record whose pane has disappeared is marked `(pane gone)`.

## The task ledger

`horch ledger` is the queue an orchestrator and its workers share: 1 SQLite
file per machine at `~/.horch/ledger.sqlite3` (`HORCH_LEDGER_DB` overrides
it). The orchestrator queues tickets (`horch ledger run new`, `add-map`,
`plan-workers`, or `horch ledger task` for a one-off) and spawns workers with
no task; each worker claims its own
(`horch ledger claim`), reports (`progress`), and cannot finish until
`horch ledger finish` has run every step of the run: check, comment-sweep,
code-sweep, complexity-sweep, recheck, land on the run branch, the run's PR, and a
cleanup that refuses to lose work. The verification profile picks which of
the checking steps a run uses (see below). Workers check in every 30 s, a watchdog
reaps a worker that stops making progress, and workers are stopped only by
the PIDs the ledger recorded (`horch ledger stop`; `horch ledger cancel` and
`run close --abandon` stop the worker of each task they cancel). The run ends
with `horch ledger run gate` and `horch ledger run close`, which needs a
settled run, a passing gate on the run-branch tip, and a merged PR (or
`--pr-declined "<reason>"`). A workspace holds at most 1 active run that is
not a solo run, and a spawn with no `--run` joins only its own workspace's
run. horch respawns a dead orchestrator (at most 1 time in 10 min and 3
times in a run); `horch fleet stop` records a deliberate stop. See
[docs/specs/task-ledger.md](docs/specs/task-ledger.md).

**Local-only runs.** A run pushes its run branch to `origin` when that remote
exists. `horch ledger run new <slug> --no-push` keeps the run on your
machine: land never pushes, the run has no `pr` finish step, and
`run close` needs no PR. A project with no remote gets a local-only run
without the flag. `horch ledger status` prints `Remote: none (local only).`
for it.

Workers may create a worktree with `horch ledger worktree new <name> --from
<ref>`, or a disposable one with `horch ledger worktree scratch <name>`.
`horch ledger worktree drop <name> --reason "<why>"` abandons a clean tree and
refuses unique commits; `--keep-branch` keeps the branch when removing the
folder. Scratch and abandoned trees do not block task completion.

### Verification profiles

`horch fleet --verify <profile>` picks how much each task is checked before
it lands. The orchestrator's `horch ledger run new` takes the run's finish
steps from it, and `horch fleet` prints it at startup. Every profile ends
with land, pr and cleanup.

| profile | steps before land | token cost |
|---|---|---|
| `full` | check, comment-sweep, code-sweep, complexity-sweep, recheck | highest: code-sweep runs up to 3 AI reviewers per round, and a ticket's `**Review:**` sets the rounds (none 0, light 1, full at most 3) |
| `light` (default) | check, comment-sweep, complexity-sweep | low: the check is the task's own command; comment-sweep is 1 `comment-remover` worker per task; complexity-sweep is a local analyser for TS/JS/Python, `gdcomplexity.py` for GDScript and clippy for Rust |
| `minimal` | check, comment-sweep | lowest: the check and 1 `comment-remover` worker per task |

```sh
horch fleet --verify full       # AI code review for risky work
horch fleet --verify minimal    # the task's check and the comment sweep
export HORCH_VERIFY=full        # your own default for every fleet
```

A run keeps the steps it was created with; `horch ledger run new --verify
<profile>` or `--steps` sets them for 1 run.

In the worker's own pane, `horch ledger finish` runs its steps detached and
returns at once; the result arrives as horch mail. `--wait` (or `--json`)
runs them in the foreground. Worktrees that no step takes to an outcome are
*parked*: `horch worktree triage` lists them with the facts for a decision,
and `horch worktree triage apply` runs the operator's decisions. See
[docs/fleet-workflow.md](docs/fleet-workflow.md#worktree-triage).

`horch ledger progress "waiting: <command>"` records a bounded background wait.
The watchdog also recognizes pending reviews and unanswered questions; these
waits reset stall counting when they end. Missing agent processes are still
detected immediately. Status shows each waiting reason and age.

## Skills, domain teams and the contributor handbook

The roster has domain teams for Unreal Engine (Git LFS, UE 5.8), Swift and
Apple platforms, design, and Domain-Driven Design. The DDD team runs a
10-step DDD workflow on a `ddd/` workspace: the orchestrator loads
`ddd-orchestrate`, stops at 2 operator review gates, and fans the tactical
steps out per bounded context. It needs Node.js 18 or later. The
orchestrator is offered a domain team only
when the project has a matching file (`offer_when`). Skills are bundled
(adapted, verbatim or own text) or come from your machine (`operator_skills`).
[docs/skills-and-teams.md](docs/skills-and-teams.md) explains how to use each
team, how to refresh a copied skill and what `horch agent-list` shows. [docs/README.md](docs/README.md) is the
contributor handbook, including the gate rules: never run the gate under
`git rebase -x`, and run it through the slot wrapper when other gates run.

**Skill groups.** Besides the craft skills, the bundle has these groups:

- `code-standard`: the fleet's code rules. The project's own `AGENTS.md`
  and linters win over it, and it wins over the craft skills and the books.
- Book skills (`book-*`, 33 of them): the method of 1 engineering, design,
  product or marketing book as steps and checks. A teammate offers them only
  in `available_skills`, and they lose every conflict with `code-standard`,
  our own skills and the project's rules.
- Workflow skills (`wf-*`, 11 of them): the guided journey of a multi-phase
  project, such as `wf-create-app` or `wf-release-readiness`, for 1 person
  without a fleet. For a fleet run, use a workflow (below).

## Workflows

A workflow is a multi-phase project for a fleet run. It lives in the folder
`workflows/wf-<name>/`: `workflow.yaml` holds the questions, the phases and the
final steps, and `guide.md` is for you. The workflows are built into horch.
Give the orchestrator your request and it picks a workflow, or use the
commands yourself:

```sh
horch workflow list                              # each workflow, with its web rule and toolchain
horch workflow search "speed up the checkout"     # the workflows that fit a request, best first
horch workflow show wf-new-feature               # the guide, the questions, the phases and the final steps
horch workflow check wf-new-feature              # prints "1 workflows, 0 problems."
horch workflow plan wf-new-feature --answer web_ui=yes --dry-run
horch workflow plan wf-new-feature --request @request.txt --answer web_ui=yes --out ai_docs/plans/search-box
horch workflow plan wf-new-feature --next        # the state of each phase of the active run
```

- `check` validates for each combination of the answers and exits 1 on a
  problem. `--tools` also looks for each program of the toolchain on your host.
- `--answer <question>=<value>` answers a question, and you repeat the flag for
  each one. A question with no default is required, and `plan` names the
  questions that need an answer. The output names each default that it used:

  ```
  Answers: data_change=no, size=standard, trust_boundary=yes, web_ui=yes
  Default used for: size, data_change, trust_boundary
  ```

- `--out` writes `MAP.md`, `request.md` and 1 ticket for each phase.
  `--request` is what you ask for, word for word, as text or as `@<file>`. The
  output gives the next commands, such as `horch ledger add-map --dry-run` and
  `horch ledger run new <slug> --verify full`.

**Workflows of your own.** A named workflow is a graph of skills, each with the
teammate that uses it. A link means "starts after, and reads the report of", and
skills with no path between them run in parallel. The file is
`~/.local/share/horch/workflows/<id>.json`, and it works in each of your
projects. The commands above take its id or its name:
`horch workflow plan "Ship a feature" --request @request.txt --out <dir>`.
`list` shows it with the source `yours`. It leaves out a workflow with a
problem, and `horch workflow check` prints the problem. `list --json` also has
these drafts, with `"state": "draft"`.

**Copy, change and share a workflow.**

- `horch workflow fork wf-bug-fix --name "My fix"` makes a copy that you can
  change. It keeps the gates, checks, reviews, loops and hooks of the original,
  and an unchanged copy gives the same plan. The copy names its original and
  takes these rules from horch each time, so an update of horch updates them.
- `horch workflow export my-fix --out my-fix.json` writes its file. Change the
  skills, the teammates, the instructions, the nodes and the links in it. Then
  `horch workflow save my-fix.json --revision <revision>` replaces the workflow.
  `horch workflow show my-fix --json` prints the revision, the problems and what
  a deleted phase takes away.
- A changed link can let a phase start before an approval or a review. horch
  allows it, and names the approval or review and each such phase at the save,
  at the import, in `show` and in the page.
- A copy of a workflow that never ran for real says "not proven by a live test"
  in `list`, `search`, `show` and the page.
- `horch workflow import their.json` shows the instructions in the file, checks
  it and adds it. `--dry-run` saves nothing. A file cannot bring a command, a
  check or a hook, and an import never replaces a workflow. Read the
  instructions before you run it, because agents follow them.

**What happens in the run.**

- **Gates.** A phase with a `Gate` question waits for your answer. The
  orchestrator records it with `horch ledger requeue`.
- **Gates with a default.** Some gates carry an answer that applies after a
  time. The orchestrator runs `horch ledger gate ask T-<n>`, which prints the
  question and restarts the time 1 time, and then
  `horch ledger gate answer T-<n> yes|no`. Your answer also replaces a default
  that already applied, unless the work is already done.
- **Demo video.** A workflow that changes a web page ends with the step `demo`.
  Its gate is `Create a demo video of the changes? (default yes after 30s)`, so
  a run that nobody watches makes the video. The videos stay in
  `ai_docs/plans/<slug>/demo/` of your main checkout, which git ignores, and
  only `docs/demo/README.md`, with the path and the length of each one, lands.
  The step needs `node`, Chrome, `ffmpeg` and `python3`.
- **Parallel build.** A later phase of some workflows is 1 placeholder ticket.
  When the map of its tickets exists, the orchestrator replaces it with
  `horch ledger add-map <MAP.md> --into T-<n> --answer '<your words>'`.
- **Review loops.** A review report ends with `Verdict: accept` or
  `Verdict: changes`. On `changes`, horch queues a fix and a new review, and
  asks you after the last round.

To add or change a workflow, see
[docs/recipes/add-workflow.md](docs/recipes/add-workflow.md).

## Hooks

A hook is a check that runs before or after an action of a worker. The key
`hooks` of a teammate, a base, a workflow or a phase declares it. horch runs
the same hooks on each harness.

```sh
horch hook list                       # the built-in hooks
horch hook list --teammate opus       # the merged hooks of 1 teammate, with the level of each
horch hook list --runs                # how often each hook passed, blocked or failed
horch hook off rust-format            # turn 1 hook off, also in the panes that run now
horch hook off rust-format --task T-3 # only for the worker of this task
horch hook on rust-format
```

`horch hook list` prints the id, the event, what a finding does, the state and
a description:

```
turn-gate  turn_end  block  on  a worker does not end its turn while its task is working and nothing wakes it
keep-landed-work  pre_finish  block  on  a branch does not revert files that other tasks landed
check-ran-tests  post_check  warn  on  a check that passed ran at least 1 test
rust-format  pre_finish  block  on  the changed Rust files are formatted
```

The base of the workers, `fleet-worker`, runs `keep-landed-work`,
`rust-format` and `check-ran-tests`. `turn-gate` is off until a teammate names
it: `turn_end: [{use: turn-gate}]`. Only the orchestrator and you can run
`off` and `on`. The switches are in `~/.config/horch/hooks.yaml`.

A hook of your own is a `run` entry: a list of words that no shell reads, with
an `id`. Only a teammate file in `~/.config/horch/teammates` can have one. A
file in a project names built-in hooks with `use`, and so does a teammate with a
`sandbox` or `horch_access: report`.

OpenCode and Prime panes run only the hooks of the ledger events
(`post_claim`, `pre_finish`, `post_check`, `post_finish`, `pre_done`).

**Categories.** Each skill (`category:` in `graph/logic.yaml`), teammate
(`categories:`) and ticket (`**Category:**`) carries 1 of 16 categories,
such as `godot`, `apple`, `web`, `product` or `general`. A category names
the field of the work, and the work kind stays in `**Kind:**`. Search uses
it to rank teammates, and `add-map` warns when a ticket's category falls
back to `general`. `horch skills show <id>` prints the category of a skill.

## Language rules

A language rule is 1 sentence about how to write code in 1 language, with the
reason and a bad and a good example. horch keeps the rules in 2 rule stores,
gives each teammate the rules of its task, and lets every retro test whether
each rule is still needed. The `humanize-code` skill writes the lessons that
become rules. With no rule file, horch behaves as before.

A rule is 1 Markdown file in the format of a Claude Code rule file, with extra
keys. The file `rust-one-job-per-function.md`:

````markdown
---
horch-rule: 1
id: rust-one-job-per-function
language: rust
paths:
  - "**/*.rs"
state: active
kind: do
detects:
  - "S:two-jobs"
---

# Give each function 1 job that its name states.

A reader can then trust the name and skip the body.

Bad:

```rust
fn save_and_notify(order: &Order) { db.insert(order); mail.send(order.owner); }
```

Good:

```rust
fn save(order: &Order) { db.insert(order); }
fn notify(order: &Order) { mail.send(order.owner); }
```
````

- `id` is kebab-case and equals the file name. `language` is a label, and
  `all` makes a general rule: it needs no `paths`, applies to every file and
  reaches every teammate first.
- `paths` are globs. Each starts with `**/`. A rule applies to a task when 1
  glob matches 1 path of the task. `*`, `?` and `{a,b}` work, and `[...]`
  does not.
- `detects` names the findings of the `humanize-code` analysers that show the
  bad pattern. A rule with no `detects` is judged by the retro worker.
- A file is at most 2000 bytes. An unknown key is kept. A higher `horch-rule`
  number is refused ("this horch is too old for rule format <n>").
- A plain Claude rule file (only `paths`) is a valid input of `horch rules
  add`, which adds the other keys.

**The 2 stores.** Both have the same layout: `<id>.md` (a rule),
`proposals/<id>.md` (waits for you), `evidence/<id>.jsonl` (append-only) and
an optional `config.yaml`.

| store | folder | who commits it |
|---|---|---|
| user | `~/.config/horch/rules/` (`%USERPROFILE%\.config\horch\rules\` on Windows) | nobody: it is yours. horch reads no `XDG_CONFIG_HOME` |
| project | `<project root>/.fleet/rules/` | your team, if it wants to share rules |

A project rule replaces a user rule with the same `id`.

**Commands.** Each command that changes a store also updates the mirror of
the current project.

```sh
horch rules add rule.md --language rust      # add a file as an active rule (--level project, --paths, --id)
horch rules list --language rust             # id, level, language, state, found and clean counts, last injection
horch rules show rust-one-job-per-function --evidence
horch rules match crates/horch/src/main.rs   # the active rules that apply to these paths
horch rules archive rust-one-job-per-function --reason "not needed"
horch rules restore rust-one-job-per-function
horch rules remove rust-one-job-per-function # deletes the file; the evidence stays
horch rules pending                          # proposals that wait for you
horch rules approve rust-one-job-per-function
horch rules decline rust-one-job-per-function --reason "too strict"
```

`horch rules edit <id> --from <file>` replaces the text of a rule, `horch rules
check` validates both stores and exits 1 with 1 line per problem, and `horch
rules brief [--task T-<n>]` prints the text that a teammate of the prompt
channel gets. `horch rules import-lessons` and `horch rules evaluate` are for
the skills `humanize-code` and `retro`. `horch rules <command> --help` lists the
flags.

**How a teammate gets its rules.** Rules reach a teammate before its first
task step.

- A **Claude** teammate reads a mirror. horch copies the active rules that match
  a tracked file of the project to `.claude/rules/horch/` and adds the line `.claude/rules/horch/`
  to `<git common dir>/info/exclude`, so no copy is committed. Claude Code loads
  each rule when the worker opens a matching file. A worker that starts in a
  worktree gets its copy in that worktree, because Claude Code loads no rules of
  the project root there. `horch ledger claim` prints 1 line:
  `LANGUAGE RULES: <n> rules apply to this task: <ids>. ...`. horch writes no
  mirror when the project tracks `.claude/rules/horch/`, and it keeps a file in
  that folder that has no `horch-rule` key. A teammate whose `setting_sources`
  leaves out `project` gets the text instead.
- **Every other teammate** (Codex, antigravity, OpenCode, pi, Prime) gets the
  text. `horch ledger claim` prints it before the ticket for the `Own` paths
  of the task. A worker with no ledger task gets it after its brief. The text
  starts with `== General rules ==` and then `== Language rules ==`, and it
  stops at `prompt_max_bytes`: language rules drop first, and the text names
  each rule it dropped. `horch rules brief` prints it again after a compaction.

A task with no `Own` path gets the general rules and no language rule. A
failure to deliver prints a `horch[<role>]: NOTE: language rules are not
delivered: ...` line, and the launch or the claim goes on.

**Settings.** `config.yaml` of a store holds these keys, all optional. The
project file overrides the user file key by key. The first line is
`horch-rules-config: 1`.

| key | default | meaning |
|---|---|---|
| `claude_mirror` | `true` | `false`: Claude gets the text, and horch writes no mirror |
| `prompt_max_bytes` | `6000` | size limit of the text of the prompt channel |
| `max_rule_bytes` | `2000` | size limit of 1 rule file |
| `auto_apply` | `true` | `false`: an archive or a restore that a script proves also waits for you |
| `archive_after_clean_runs` | `5` | an active rule is archived after this many clean runs in a row |
| `remove_after_clean_runs` | `5` | an archived rule is proposed for removal after this many clean runs in a row |
| `remove_after_days` | `180` | ... or after this many days in the archive |
| `reword_after_found` | `2` | an injected rule that failed this many times is proposed for a new text |

To turn the mirror off, set `claude_mirror: false` in `config.yaml`, then run
`horch rules sync --remove` in the project. `horch rules sync` writes the
mirror again.

**What the retro does with rules.** The retro task has the ledger check
`horch rules evaluate --run <slug> --check`, so it cannot be skipped. It reviews
the code that the run changed with the `humanize-code` analysers, and each rule
that matches a changed file gets 1 verdict from the recorded evidence: keep,
reword, archive, restore or remove. An analyser that cannot run gives
`unmeasured`, never `clean`.

A rule that horch always injects never shows whether the pattern would come
back without it. So archiving is the test. After 5 clean runs in a row horch
archives the rule and stops injecting it. If a later review finds the pattern,
the rule is needed and comes back, and it then needs twice as many clean runs
before the next test. If 5 more matching runs stay clean, the rule is not
needed, and the retro proposes to remove it.

A script applies an archive or a restore that it proves from evidence without
asking you. `horch rules restore` and `horch rules archive` undo each of them.
A new rule, a new text and a removal always wait for you in 1 list:
`horch rules pending --run <slug>` prints what a script applied, what waits and
what stays. `horch rules approve <id>` and `horch rules decline <id>` answer it.
A declined lesson is not proposed again.

Decisions: [0242](docs/adr/0242-claude-reads-language-rules-from-a-mirror-in-the-project-and-every-other-harness-gets-them-as-text.md),
[0242](docs/adr/0242-claude-reads-language-rules-from-a-mirror-in-the-project-and-every-other-harness-gets-them-as-text.md)
and [0243](docs/adr/0243-a-language-rule-keeps-its-evidence-and-a-retro-archives-it-to-test-that-it-is-still-needed.md).

## ui-prop-tester: property testing for web and terminal UIs

`ui-prop-tester` is a second binary in this workspace (`crates/ui-prop-tester`).
It walks a web page in Chromium or a program in a pseudo-terminal with seeded
random actions and checks temporal properties after every step. It is not
part of a horch release archive; build it from a checkout:

```bash
cargo install --path crates/ui-prop-tester
ui-prop-tester browser test --headless --time-limit 60s --output-path run.trace http://localhost:3000
ui-prop-tester terminal test --actions-max 200 --output-path repl.trace python3 -q
ui-prop-tester trace run.trace
ui-prop-tester browser shrink --trace run.trace --output-path min.trace
```

Exit 0 means no violation within the limits, 1 an operational error, 2 a
property violation. The bundled `ui-prop-tester` skill
([skills/ui-prop-tester/SKILL.md](skills/ui-prop-tester/SKILL.md)) teaches
agents the workflow and the specification API; `qa-engineer` and
`frontend-developer` can load it. The behaviour spec is
[docs/specs/ui-prop-tester.md](docs/specs/ui-prop-tester.md).

## Keeping the docs current

`herdr-docs/` is a mirror of the Herdr documentation for both pane hosts.
`herdr-docs/README.md` names the version of each source.

| Folder | Covers | Source |
| --- | --- | --- |
| `herdr-docs/tui/` | `herdr`, the TUI server | <https://herdr.dev/tui/docs/> |
| `herdr-docs/core/` | `herdr-core` (`hc`) | the latest release of <https://github.com/herdrdev/herdr-core> |
| `herdr-docs/app/` | `herdr-app`, the Herdr desktop app | the latest release of <https://github.com/herdrdev/herdr-app> |

Refresh it any time:

```bash
just herdr-docs              # writes to ./herdr-docs
just herdr-docs --dry-run    # report what would change
```

It lists the TUI pages from the site's sitemap and converts each to markdown.
For `herdr-core` and `herdr-app` it takes the README, the changelog, `docs/`,
`schema/` and each `SKILL.md` as they are at the latest release tag. It
removes local files for pages that no longer exist, so the directory stays a
faithful mirror. If any page fails, nothing is deleted that run - a partial
picture is not a safe basis for deleting documentation.

## Installing Herdr

```bash
herdr-install                # latest stable (preview on Windows)
herdr-install --dry-run      # report what would be installed
herdr-install --channel preview
```

It reads the same release manifests as `herdr update`, so installs and updates
agree on what "latest" means, and verifies the published sha256 when the channel
provides one.

On macOS and Linux it writes one binary to `~/.local/bin/herdr`. On Windows it
uses the preview channel - the only one publishing a Windows asset while native
Windows support is in beta - and unpacks the release with its ConPTY runtime into
a versioned directory, pointing `current` and the PATH directory at it by
junction, so an update never overwrites a running `herdr.exe`.

## Updating the agent CLIs

`horch fleet` and `horch orchestration` update every installed agent CLI
before the first pane starts, to its newest release that is at least 7 days
old (see [Release cooldown](#release-cooldown)). Each CLI runs its own update
command, which knows how it was installed (native, Homebrew, npm):

| harness     | update command        |
|-------------|-----------------------|
| claude      | `claude update`       |
| codex       | `codex update`        |
| opencode    | `opencode upgrade`    |
| antigravity | `agy update`          |
| pi          | `pi update --self`    |
| prime       | `prime-agent update`  |

```bash
horch update                 # the same step, on demand; exits 1 if 1 CLI is not updated
horch update codex pi        # only these
horch update herdr           # herdr too - read the warning below
horch fleet --no-update      # start a fleet without the update step
```

The updaters run at the same time. Each one gets `HORCH_UPDATE_TIMEOUT_MS`
(default 180000; a Homebrew `codex update` alone can take a minute). A CLI
that is not on `PATH` is skipped. A failed updater prints 1
`horch: NOTE: update:` line, and the fleet still starts on the build it has.
An updater that still runs at the time limit is not killed, because a
package manager stopped mid-install can leave no CLI. horch prints
`still running after N s, not waited for` and goes on.

Several fleets can start on 1 host. Each CLI has 1 lock and 1 mark under
`${XDG_STATE_HOME:-~/.local/state}/horch/update/`, so only 1 updater of a
CLI runs at a time, for at most 1 h. This folder does not follow
`HORCH_STATE_DIR`: a scratch fleet updates the same installed CLIs. The fleet step skips a CLI that another horch updates
(`another horch is updating it`) and a CLI whose last update succeeded
less than 24 h ago (`updated at <time>, less than 24 h ago`).
`horch update` skips only the first: you asked for it. It exits 1 when 1 CLI
failed, still runs, or is updated by another horch. The updater output is
in `update/<cli>.stdout.log` and `.stderr.log` in that folder.
When `cpx` is the Claude launcher, `claude` updates, because `cpx` only
launches it. `HORCH_NO_UPDATE=1` skips the step like `--no-update`.

Panes do not update during a fleet run: Claude panes get
`DISABLE_AUTOUPDATER=1` and Codex panes `check_for_update_on_startup=false`.
A pane never updates its own CLI. A CLI can still change under a running
fleet: an updater left running, or the update step of a later fleet start,
replaces it.

herdr is never in the default list. A herdr release can change the
client/server protocol, and then `herdr update` offers to stop the herdr
server, which closes every pane, a running fleet included. `horch update herdr`
prints that warning and runs `herdr update` attached to your terminal, so you
answer herdr's question yourself.

### Release cooldown

A hijacked package does its harm in the first days after its release, before
it is caught and pulled. So the update step installs no release younger than
7 days (`HORCH_UPDATE_COOLDOWN_DAYS`):

- Before an updater runs, horch reads the publish time of the CLI's newest
  release from the npm registry: `@anthropic-ai/claude-code`, `@openai/codex`,
  `opencode-ai` and `@earendil-works/pi-coding-agent`. The native and
  Homebrew builds carry the same version numbers. A release younger than the
  cooldown holds the updater back, and the CLI keeps the build it has:
  `update: claude: 2.1.311 is 1 day old, under the 7-day cooldown (skipped)`.
- Antigravity and Prime publish no release dates horch can read, so the
  cooldown cannot pass and their updaters do not run:
  `update: prime: no release dates to check against the 7-day cooldown (skipped)`.
  Update them yourself (`agy update`, `prime-agent update`) when you have
  checked a release.
- An updater that runs gets the same cooldown for the package managers it
  may call, so it installs no dependency younger than 7 days either:
  `npm_config_before` (npm), `PNPM_CONFIG_MINIMUM_RELEASE_AGE` (pnpm),
  `YARN_NPM_MINIMAL_AGE_GATE` (yarn), `UV_EXCLUDE_NEWER` (uv) and
  `PIP_UPLOADED_PRIOR_TO` (pip). These replace your own values for the
  updater only. bun reads its cooldown only from `bunfig.toml`
  (`[install] minimumReleaseAge = 604800`), and Homebrew and the native
  installers have none, so the release check above is what guards them.
- When the registry cannot be reached, nothing updates: each CLI prints 1
  `horch: NOTE: update:` line, and the fleet starts on the builds it has.

Fast-moving CLIs often have a release younger than 7 days, so they update
less often: only when their newest release has been out for a week.
`HORCH_UPDATE_COOLDOWN_DAYS=0` turns the cooldown off.

## Environment

| variable             | effect                                                        |
|----------------------|---------------------------------------------------------------|
| `HORCH_CLAUDE_BIN`   | Which Claude CLI to launch. Defaults to `cpx` if on PATH, else `claude` |
| `HORCH_CODEX_BIN`    | Which Codex CLI to launch. Defaults to `codex`                 |
| `HORCH_OPENCODE_BIN` | Which OpenCode CLI to launch. Defaults to `opencode`           |
| `HORCH_PI_BIN`       | Which pi CLI to launch. Defaults to `pi`                       |
| `HORCH_PRIME_BIN`    | Which Prime Agent CLI to launch. Defaults to `prime-agent`     |
| `HORCH_ANTIGRAVITY_BIN` | Which Antigravity CLI to launch. Defaults to `agy`          |
| `HORCH_STATE_DIR`    | Where ledgers live                                             |
| `HORCH_PROJECT_DIR`  | Which project a ledger belongs to. Defaults to the cwd         |
| `HORCH_WORKSPACE_ID` | Target workspace, when not running inside a herdr pane         |
| `HORCH_BALANCE`      | Usage-limit gate: `auto` (default), `advise` or `off`          |
| `HORCH_NOW`          | Pin the clock (RFC 3339), for tests; announced on stderr       |
| `HORCH_QUOTA_FILE`   | Read pool states from this file and never probe (tests, drills) |
| `HORCH_NO_UPDATE`    | `1` skips the agent CLI update step of `horch fleet`, like `--no-update` |
| `HORCH_VERIFY`       | The verification profile of `horch fleet` and `horch ledger run new`: `full`, `light` (default) or `minimal`, like `--verify` |
| `HORCH_UPDATE_TIMEOUT_MS` | The time limit of 1 agent CLI updater. Defaults to 180000 |
| `HORCH_UPDATE_COOLDOWN_DAYS` | How old an agent CLI release must be before the update step installs it. Defaults to 7; `0` turns the cooldown off |
| `HORCH_BACKEND`      | Pane host backend: `herdr` (`herdr server` / CLI/TUI) or `hc` (`herdr-core` + Herdr desktop app). Overrides terminal auto-detection (`--backend` overrides this) |
| `HORCH_HERDR_BIN`    | Which `herdr` CLI to drive. Defaults to `herdr`                |
| `HORCH_HC_BIN`       | Which `hc` CLI to drive on the `hc` backend. Defaults to `hc`  |
| `HORCH_HERDR_APP_BIN` | Which `herdr-app` CLI to drive on the `hc` backend. Defaults to `herdr-app` |
| `HORCH_SQLITE3_BIN`  | Which `sqlite3` reads OpenCode's database                       |
| `HORCH_OLLAMA_BIN`   | Which `ollama` the local-pool check asks                       |
| `HORCH_OPENCODE_DB`  | OpenCode's database. Defaults to `~/.local/share/opencode/opencode.db` |
| `CODEX_HOME`         | The codex home a private one is mirrored from. Defaults to `~/.codex` |
| `HERDR_INSTALL_DIR`  | Where `herdr-install` puts herdr                               |

## Layout

```
crates/
  horch-core/         The domain: roster, harnesses, routing, executions,
                      messaging, workspace, telemetry, the task ledger
  horch/              The horch CLI
  horch-marketplace/  Skill sources, installs and the lockfile
  horch-e2e/          Fake harness binaries and the hermetic end-to-end tests
  herdr-install/      The Herdr CLI installer
  herdr-docs-sync/    The documentation mirror
herdr-docs/           The mirrored documentation
```

## Architecture

`horch` is a thin CLI over `horch-core`. Rust decides whatever can be decided
deterministically; an agent decides only where semantic judgment is needed.

- `horch/src/bootstrap.rs` reads the process environment once into a
  `RuntimeContext`. Nothing else reads it: core code takes the context or
  explicit parameters (`arc_05_no_ambient_env_in_core`).
- A command parses its flags, calls core, and prints the result. It picks
  an exit code (`horch/src/exit.rs`) from an error's type, never from its
  message text (`arc_22_no_error_string_matching`).
- Each `horch-core` module owns one part of the domain. Callers import an
  item from the module that owns it; there are no re-export shims, and an
  item nothing outside the crate uses is `pub(crate)` (`arc_25_no_shim_modules`).

| module | owns |
|---|---|
| `runtime` | the process boundary: `RuntimeContext`, paths, binary overrides |
| `roster`, `prompts` | `teammates/` files, layering, `--check`, briefing rendering |
| `skills` | skill catalogs, activation plans, launch bundles |
| `harness` | one adapter per agent CLI (claude, codex, OpenCode, pi, Prime, Antigravity) and the launch flow |
| `routing` | quota-aware routing: policy, quota view, decisions |
| `execution` | executions: model, the ledger record and store, spawn plan, lifecycle |
| `messaging`, `workspace` | the brief, mailbox and delivery; the herdr client, tiling and balancing |
| `telemetry`, `usage` | live token telemetry; what a run cost |
| `vcs` | git and landing |
| `taskledger` | the task ledger: tasks, workers, finish steps, wakes, session records |
| `workflows` | the `workflows/` files: schema, validator and planner |
| `hooks` | the runner of the `hooks` of a teammate, base, workflow and phase |

The spec is `docs/specs/architecture.md`.

New contributors: start with [the handbook in `docs/`](docs/README.md).

## Tests

```bash
just gate               # the per-commit gate: the checks and tests that your change can affect
just gate --all         # every check and every test
just verify             # build, every test, requirement coverage, the e2e story
cargo test              # unit tests, no herdr server needed
horch smoke messaging   # against a live herdr server
horch smoke fleet
horch smoke tile
```

The smoke checks are the acceptance tests: they exercise the real herdr socket
API, the mailbox, the ledger and pane self-close, and they are what to run after
a herdr upgrade.
