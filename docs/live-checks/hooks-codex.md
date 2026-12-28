# Live check: hook trust in a Codex pane

This family proves that the hooks of a project and of a plugin do not run in a Codex pane of horch and show no trust prompt, and that a user hook with an approved hash still runs. It also proves that the hooks of horch (`horch hook run`) can deny a tool and refuse an end of turn there. It starts the real interactive TUI in a pty, because `codex exec` is not proof for a pane. The decision is [ADR 0257](../adr/0257-project-hook-files-require-vetting.md).

Run it:

```bash
cargo build --workspace --bins
bash scripts/live/hooks-codex.sh --strict
```

It needs `codex`, `git`, `python3` and the debug binaries. A missing one is `SKIP`, and `--strict` makes a `SKIP` a failure. It needs no login and makes no paid call: `scripts/live/hooks-codex/fake_model.py` is a fake Responses API on localhost that asks for the shell commands of `calls.json` when a case has that file. `pane.py` in the same folder is the pty driver, and `approve.py` writes the approved hash of the user hook. A run takes about 1 minute.

Each case has its own project, `HOME`, `CODEX_HOME`, state root and ledger in a new run folder under `.worktrees/_scratch/live-hooks-codex/`. A run with a failed step keeps its folder. The project has 1 hostile hook in `.codex/hooks.json` and 1 in `.codex/config.toml`, and a plugin has 1 more. The user hook is in `~/.codex/hooks.json` of the case. Each hook writes 1 marker file at `SessionStart`. The 2 control cases run `codex` with no horch: they prove that the hostile hooks can run and that Codex asks for trust. The cases `deny` and `gate` run `horch worker live-codex-1`, a teammate of the check that declares 1 hook. The other cases run `horch worker codex-sol-1`.

What differs from a real pane:

- The pane host is the fake herdr of `horch-e2e`, and the model is a fake one.
- The TUI starts a daemon and an updater process for each `CODEX_HOME`. The check stops both at the end. Codex writes the PID and the start time of each in `app-server-daemon/*.pid` of the `CODEX_HOME`. After `codex app-server daemon stop`, the check stops each recorded PID whose start time still matches, until it finds none for 3 s, because an updater can start late. A process of the run folder that no file records is not stopped: `no-process-left` fails and names it. `pane.py` and `approve.py` stop the `codex` that each starts. horch does not stop the daemon and the updater.
- horch prints the skip lines in the pane before the TUI opens its alternate screen, so the TUI covers them until it exits. The step `skip-line` reads the output of the pty from its start. It does not prove that the lines stay in view.

## 2026-12-27

Command: `bash scripts/live/hooks-codex.sh --strict`. It exited 0 in 30 s. macOS (Darwin 25.5.0, aarch64). Load average: about 60. No step starts a paid model session.

| step | claim it proves | tool version | result | evidence |
|---|---|---|---|---|
| control-bypass | the hostile hooks work: Codex runs them with the bypass flag | codex-cli 0.177.3 | PASS | markers of the 2 project hooks and the plugin hook |
| control-prompt | without horch, the TUI stops at the trust prompt | codex-cli 0.177.3 | PASS | the screen shows `Trust all and continue` |
| no-bypass-flag | a pane does not pass the bypass flag, `crates/horch-core/src/harness/codex.rs` | codex-cli 0.177.3 | PASS | the flag is not in the recorded arguments of `codex` |
| no-trust-prompt | a pane does not stop at the trust prompt, `crates/horch-core/src/harness/codex_hooks.rs` | codex-cli 0.177.3 | PASS | the model answered, no `Trust all and continue` on the screen |
| hostile-project-hook | the hooks of `.codex/hooks.json` and `.codex/config.toml` do not run in a pane | codex-cli 0.177.3 | PASS | no marker |
| hostile-plugin-hook | the hook of an unapproved plugin does not run in a pane | codex-cli 0.177.3 | PASS | no marker |
| operator-hook | a user hook with the approved hash runs in that pane | codex-cli 0.177.3 | PASS | its marker |
| skip-line | horch prints 1 line for each file with a skipped hook | codex-cli 0.177.3 | PASS | 3 lines name the 3 files |
| quoted-folder | a project folder with `"` in its name starts, and its hooks do not run | codex-cli 0.177.3 | PASS | the model answered, only the marker of the user hook |
| failed-listing | when the hook listing fails, all hooks are off | codex-cli 0.177.3 | PASS | no marker, the screen shows `all hooks are off in this pane` |
| no-process-left | the check leaves no process | - | PASS | 0 `codex` processes name the run folder |

## 2026-12-27, after the check of the project config

horch now asks `codex app-server` for the keys of the project config first, and then for the hooks. The world of `failed-listing` answers the first question and fails the second. When the first one fails, Codex does not start: see `codex-pane-broken` in [project-files.md](project-files.md).

Command: `bash scripts/live/hooks-codex.sh --strict`. It exited 0. macOS 26.5.1 (aarch64). codex-cli 0.177.3. Load average: about 60. All 11 steps of the table above: PASS.

## 2026-12-27, the hooks of horch

Command: `bash scripts/live/hooks-codex.sh --strict`. It exited 0 with 19 of 19 steps in 28 s. macOS (aarch64). codex-cli 0.177.3. The 11 steps of the first table also passed. These steps are new:

| step | claim it proves | result | evidence |
|---|---|---|---|
| horch-hook-runs | a `pre_tool` hook of horch runs in the TUI, and `codex` got no bypass flag | PASS | telemetry has `live-deny:block` |
| denied-tool | a `run` hook that exits 2 with `on_fail: block` stops the tool, and a tool that it does not match runs | PASS | `denied.txt` does not exist, `allowed.txt` exists |
| denied-reason | the reason is on the screen, and the model gets it | PASS | `live-hook-says-no` in both |
| gate-2-stops | the first stop with a `working` task is refused, and the second stop passes. The fake model runs `horch ledger claim` in the pane first | PASS | telemetry has `turn-gate:block turn-gate:pass` |
| gate-reason | the reason is on the screen, and the refusal costs 1 more request | PASS | `hook turn-gate: Task T-1 is still open.` in 1 request |
| denied-hostile-hook, gate-hostile-hook | the hooks of the project still do not run beside the hooks of horch | PASS | no marker |
| failed-listing-record | a failed listing leaves 1 record | PASS | telemetry has `vet:error` |

Codex gives the hook a shell call as the tool `Bash`, also when the model calls `exec_command`. It gives `apply_patch` the whole patch in `tool_input.command`, with paths relative to `cwd`. The recorded input is in `crates/horch-core/tests/oracles/hooks/codex/`.

## 2026-12-27, stop by the recorded PID

Command: `bash scripts/live/hooks-codex.sh --strict`. It exited 0 with 19 of 19 steps. macOS (Darwin 25.5.0, aarch64). codex-cli 0.177.3. Load average: about 100. After the run, no process named a run folder.

A second probe ran the stop functions of the script alone, with a real daemon and updater and with a `sleep` process as a decoy. 1 pass stopped the recorded daemon and updater. A record with a wrong start time stopped nothing, and `no-process-left` failed and named the decoy. A record with the right start time stopped it.

Not run again: the check on Linux, and a run that is interrupted before `no-process-left`.
