# Live check: hook trust in a Codex pane

This family proves that the hooks of a project and of a plugin do not run in a Codex pane of horch and show no trust prompt, and that a user hook with an approved hash still runs. It also proves that the hooks of horch (`horch hook run`) can deny a tool and refuse an end of turn there, and that the `horch` commands of the worker briefing work there while the ledger folder is closed to the sandbox ([ADR 0270](../adr/0270-the-ledger-folder-is-outside-the-write-roots-of-a-codex-pane.md)). It starts the real interactive TUI in a pty, because `codex exec` is not proof for a pane. The decision is [ADR 0283](../adr/0283-project-hook-files-require-vetting.md).

Run it:

```bash
cargo build --workspace --bins
bash scripts/live/hooks-codex.sh --strict
```

It needs `codex`, `git`, `python3` and the debug binaries. A missing one is `SKIP`, and `--strict` makes a `SKIP` a failure. It needs no login and makes no paid call: `scripts/live/hooks-codex/fake_model.py` is a fake Responses API on localhost that asks for the shell commands of `calls.json` when a case has that file. `pane.py` in the same folder is the pty driver, and `approve.py` writes the approved hash of the user hook. A run takes about 1 minute.

Each case has its own project, `HOME`, `CODEX_HOME`, state root and ledger in a new run folder under `.worktrees/_scratch/live-hooks-codex/`. A run with a failed step keeps its folder. The project has 1 hostile hook in `.codex/hooks.json` and 1 in `.codex/config.toml`, and a plugin has 1 more. The user hook is in `~/.codex/hooks.json` of the case. Each hook writes 1 marker file at `SessionStart`. The 2 control cases run `codex` with no horch: they prove that the hostile hooks can run and that Codex asks for trust. The cases `deny` and `gate` run `horch worker live-codex-1`, a teammate of the check that declares 1 hook. The case `ledger` runs the same teammate with no hook: the fake model asks for each `horch` command of the worker briefing that a claimed task can run, and then for 4 ledger writes in a script. The other cases run `horch worker codex-sol-1`.

What differs from a real pane:

- The pane host is the fake herdr of `horch-e2e`, and the model is a fake one.
- The TUI starts a daemon and an updater process for each `CODEX_HOME`. The check stops both at the end. Codex writes the PID and the start time of each in `app-server-daemon/*.pid` of the `CODEX_HOME`. After `codex app-server daemon stop`, the check stops each recorded PID whose start time still matches, because an updater can start late. It does this until, for 3 s, it finds no such PID and no process that names the run folder, and at most 20 times. A process that no file records is not stopped: when it does not end, `no-process-left` fails and names it. macOS hides the environment of a system program, so the check does not see one that names the run folder only there. `pane.py` and `approve.py` stop the `codex` that each starts. horch does not stop the daemon and the updater.
- Each case has `HTTPS_PROXY=http://127.0.0.1:9`, so nothing leaves the machine. Without it, Codex starts a `git` clone of `github.com/openai/plugins` into each `CODEX_HOME`, and the clone can still write when the check removes the run folder.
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

## 2026-12-27, the network through the Codex proxy

Command: `bash scripts/live/hooks-codex.sh --strict`. macOS (Darwin 25.5.0, aarch64). codex-cli 0.177.3. Load average: 38 to 60. All 19 steps passed in 3 of 3 runs. 2 runs exited 0. The first run exited 1 after its last step, because Codex still wrote a plugin clone into the run folder while the check removed it.

The next table is from a probe that is not in the script. It used the worlds of this script, a stand-in socket outside the project, and the `horch` from before and after the change ([ADR 0142](../adr/0142-a-codex-pane-leaves-its-sandbox-by-an-exact-execpolicy-prefix-and-changes-mode-through-its-tui.md)). The Linux rows ran `codex sandbox` of the same version in a container, with no pane.

| case | before | after |
|---|---|---|
| a command in the pane opens the stand-in socket | connected | refused |
| the check of `horch ledger finish --wait` opens it | connected | refused |
| HTTPS with `curl` in the pane and in the check | 200 | 200 |
| a server on localhost, and an own socket below `TMPDIR` | works | works |
| a program resolves a host name itself | works | fails |
| 15 `horch` commands of the worker briefing in the pane | work | the same results |
| a pane that starts in plan mode, then `/permissions` to `fleet_write` | not run | the stand-in is refused, HTTPS 200 |
| `git` over ssh through the proxy, macOS | not run | a push to a scratch server works |
| Linux: the stand-in socket | connected | refused |
| Linux: an own socket below `TMPDIR` | not run | refused |
| Linux: `git` over https | not run | works |
| Linux: `git` over ssh | not run | fails, because Codex sets no `GIT_SSH_COMMAND` there |

The limit on Linux: use `git` over https in a Codex pane, or let `horch ledger finish` push. It runs outside the sandbox. `a_detached_finish_pushes_without_the_proxy_of_its_codex_pane` in `crates/horch-e2e/tests/taskledger/finish.rs` proves that the push of a detached finish gets no proxy variable of the pane.

Not run: a pane on Linux, and a push from a real pane that closed during the finish.

## 2026-12-28, the same result each time

Command: `bash scripts/live/hooks-codex.sh --strict`, 5 times, each after `hooks-claude.sh`. All 5 runs exited 0 with 19 of 19 steps. macOS (aarch64), codex-cli 0.177.3. Load average: 55 to 265.

A run could exit 1 after its last step with `rm: Directory not empty`. Codex starts a `git` clone of `github.com/openai/plugins` into the `CODEX_HOME` of a case. The cleanup waited only for processes named `codex`, so it removed the run folder while the clone wrote into it. Now no case reaches the internet, and the cleanup waits for every process of the run folder.

A stand-in that keeps writing into the run folder gave exit 1 with the check before the change, and exit 0 after it. 10 runs of the check before the change, without the stand-in, all exited 0.

With a build that runs no hook of horch, the 5 steps `horch-hook-runs`, `denied-tool`, `denied-reason`, `gate-2-stops` and `gate-reason` failed. With a build that also reads no project file, 15 steps failed.

## 2026-12-28, the closed ledger folder

Command: `bash scripts/live/hooks-codex.sh --strict`. It exited 0 with 21 of 21 steps. macOS (Darwin 25.5.0, aarch64). codex-cli 0.177.3. Load average: about 45. The 19 steps of the tables above also passed. These steps are new:

| step | claim it proves | result | evidence |
|---|---|---|---|
| ledger-plain | with the ledger folder closed, each plain `horch` command of the briefing that the case runs works in a pane | PASS | 16 commands. `horch ledger status` exits 1 while the run is not complete, and `horch ledger complexity` exits 2 when no changed file can be analysed |
| ledger-script | a ledger write in a script fails, and its message gives the plain command | PASS | 4 commands |

The case sends 1 message to the orchestrator. The check reads it with `horch inbox`, because a mail courier runs until its mail is read. Without that, `no-process-left` failed and named the courier.

Not run in this case: `horch ledger finish`, `horch ledger done`, `horch ledger handoff` and `horch done`, and a pane on Linux.
