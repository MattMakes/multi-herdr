# Live check: hooks in an Antigravity pane

This family proves that the hooks of a project and of its plugins do not run in an Antigravity (`agy`) pane of horch, and that the hooks of the operator and of horch run. It starts the real interactive TUI in a pty, because `agy -p` is not proof for a pane.

Run it:

```bash
cargo build --workspace --bins
bash scripts/live/hooks-agy.sh --strict
```

It needs `agy`, `git`, `python3` and the debug binaries. A missing one is `SKIP`, and `--strict` makes a `SKIP` a failure. It needs no login and makes no paid call: `scripts/live/hooks-agy/fake-model.py` is a fake Gemini API on localhost that asks for the calls of `calls.json` and then for 1 `run_command` call. `KEEP_RUN=1` keeps the run folder. The pty driver and the pane setup are in `scripts/live/hooks-claude/` (`tui.py`, `pane.sh`), and both checks use them.

Each case has its own project, `HOME`, state root and ledger under `.worktrees/_scratch/live-hooks-agy/`. A pane case runs `horch worker` with a fake herdr, so horch lists the hooks and builds the command line. The control case runs `agy` with no horch: it proves that the hostile project works. The hostile project has a hook with a tab in its name in `.agents/hooks.json` and a hook in `.agents/plugins/live/hooks.json`. Each hook writes 1 marker file for its event.

The TUI uses the fake model with `GEMINI_API_KEY=dummy`, `GOOGLE_GEMINI_BASE_URL`, `--no-server` and `--settings '{"modelProvider":"gemini"}'`. horch removes the 2 variables, so a wrapper script sets them again. A new `HOME` shows the color scheme picker first. The check skips it with `cache/onboarding.json`.

The cases with a horch hook use `permission_mode: bypassPermissions`, because horch starts no `run` hook on a tool event in an `auto` pane. At most 4 panes run at the same time: with 8, `agy models` took more than its limit of 20 s and horch refused each launch.

## 2026-12-27, the hooks of horch

Command: `bash scripts/live/hooks-agy.sh --strict`. It exited 0 with 22 of 22 steps. macOS (aarch64), agy 1.6.4. The 9 steps of the first run below passed again. The new steps:

| step | claim it proves | result | evidence |
|---|---|---|---|
| pane-deny-tool, pane-deny-runner | a `pre_tool` hook with `on_fail: block` stops the tool, and the model gets the reason | PASS | no `ran.txt`, the reason is in the tool result, runs `live-deny:block` |
| pane-gate-2-stops, pane-gate-reason | the first stop with a `working` task is refused with the reason, and the second stop passes | PASS | runs `turn-gate:block turn-gate:pass`, and the next model request has `hook turn-gate: Task T-1 is still open.` |
| pane-resume-tool, pane-resume-session, pane-resume-runner | a session that `--conversation` resumes still runs the hooks | PASS | runs `live-deny:block live-deny:block`: 1 for each session |
| pane-resume-file | the resume writes `hooks.json` again: a hook that was put in the file before the resume does not run | PASS | no marker |
| pane-twin-a-tool, pane-twin-b-tool, pane-twin-a-runner, pane-twin-b-runner | 2 sessions at the same time with 1 shared `~/.gemini` each use their own spec | PASS | each tool result has the words of its own pane, 1 run in each |
| offered-tools | the installed version and the tools that it offers are the recorded ones | PASS | 15 tools, all in `crates/horch-core/tests/oracles/hooks/antigravity/offered-tools.json` |

This run found 5 things:

- agy 1.6.4 offers `write_file` and `edit_file` with the argument `Path` to `gemini-4-hydrogen-medium` and `gemini-4-neon-high`. It answers `unknown tool` for `write_to_file`, `replace_file_content` and `multi_replace_file_content`. The adapter knows both sets.
- `agy` has no field for a message that blocks nothing, so a warning of a hook does not reach the model. It is in the recorded hook runs.
- An answer with no text keeps the permission question of `agy`: a hook that passes does not approve the tool.
- A turn that the operator stops with Esc runs no `Stop` hook, so `turn-gate` does not start it again.
- `agy` moves a command that takes more than 10 s to the background, and the end of that command starts a new turn. `turn-gate` then refuses the first stop of that turn too. So the script claims the task itself, and the fake model holds its first reply until the claim is done.

Not tested: 2 sessions on 1 shared `agy` server. `agy server start` needs a login. The command names the spec by its absolute path, so it does not use the environment of the server.

## 2026-12-27

Command: `bash scripts/live/hooks-agy.sh --strict`. It exited 0 in 19 s. macOS (aarch64). Load average: about 125.

| step | claim it proves | tool version | result | evidence |
|---|---|---|---|---|
| control-project-hook | the TUI runs the hooks of `.agents/hooks.json` in a trusted project | agy 1.6.4 | PASS | markers of `SessionStart`, `PreToolUse`, `PostToolUse` and `Stop` |
| control-plugin-hook | the TUI runs the hooks of a project plugin | agy 1.6.4 | PASS | markers of the same 4 events |
| pane-project-hook | the project hook, with a tab in its name, does not run in a pane (`crates/horch-core/src/harness/antigravity.rs`) | agy 1.6.4 | PASS | 1 tool call, no marker |
| pane-plugin-hook | the plugin hook does not run in a pane | agy 1.6.4 | PASS | 1 tool call, no marker |
| pane-operator-hook | a hook of `~/.gemini/config/hooks.json` still runs in that pane | agy 1.6.4 | PASS | markers of the 4 events |
| pane-tab-hook-line | horch prints 1 line for the project hook, with the tab as `\t` | agy 1.6.4 | PASS | 1 line |
| pane-plugin-hook-line | horch prints 1 line for the plugin hook | agy 1.6.4 | PASS | 1 line |
| pane-forced-hook | a project hook with `"enabled": true` stops the launch, because horch cannot switch it off | agy 1.6.4 | PASS | 1 line with the reason, no marker, no model call |
| no-process-left | the check leaves no process | - | PASS | 0 processes name the run folder |

### Time of the hook listing

horch runs `agy --output-format json -p "/hooks"` before each launch. 5 runs with the real login, in this repository, with a reader that waits for the end of the output. Load average: about 80.

| run | seconds | exit code |
|---|---|---|
| 1 | 7.1 | 0 |
| 2 | 6.2 | 0 |
| 3 | 6.5 | 0 |
| 4 | 5.0 | 0 |
| 5 | 5.9 | 0 |

The first limit of 5 s was too short: an earlier run of this check failed with `it gave no answer in 5 s`, although `agy` was good. The limit is now 20 s. A good listing ends early. A listing over the limit refuses `agy`, and the message says that it timed out.
