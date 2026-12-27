# Live check: project hooks in an Antigravity pane

This family proves that the hooks of a project and of its plugins do not run in an Antigravity (`agy`) pane of horch, and that the hooks of the operator still run. It starts the real interactive TUI in a pty, because `agy -p` is not proof for a pane.

Run it:

```bash
cargo build --workspace --bins
bash scripts/live/hooks-agy.sh --strict
```

It needs `agy`, `git`, `python3` and the debug binaries. A missing one is `SKIP`, and `--strict` makes a `SKIP` a failure. It needs no login and makes no paid call: `scripts/live/hooks-agy/fake-model.py` is a fake Gemini API on localhost that asks for 1 `run_command` call. `KEEP_RUN=1` keeps the run folder. The pty driver and the pane setup are in `scripts/live/hooks-claude/` (`tui.py`, `pane.sh`), and both checks use them.

Each case has its own project, `HOME`, state root and ledger under `.worktrees/_scratch/live-hooks-agy/`. A pane case runs `horch worker` with a fake herdr, so horch lists the hooks and builds the command line. The control case runs `agy` with no horch: it proves that the hostile project works. The hostile project has a hook with a tab in its name in `.agents/hooks.json` and a hook in `.agents/plugins/live/hooks.json`. Each hook writes 1 marker file for its event.

The TUI uses the fake model with `GEMINI_API_KEY=dummy`, `GOOGLE_GEMINI_BASE_URL`, `--no-server` and `--settings '{"modelProvider":"gemini"}'`. horch removes the 2 variables, so a wrapper script sets them again. A new `HOME` shows the color scheme picker first. The check skips it with `cache/onboarding.json`.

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
