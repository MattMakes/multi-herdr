# Live check: project hooks in a Claude pane

This family proves that the hooks of a project do not run in a Claude Code pane of horch, and that a project cannot switch off the hooks that horch gives with `--settings`. It starts the real interactive TUI in a pty, because `claude -p` is not proof for a pane.

Run it:

```bash
cargo build --workspace --bins
bash scripts/live/hooks-claude.sh --strict
```

It needs `claude`, `git`, `python3` and the debug binaries. A missing one is `SKIP`, and `--strict` makes a `SKIP` a failure. It needs no login and makes no paid call: `scripts/live/hooks-claude/fake-model.py` is a fake Messages API on localhost that asks for 1 Bash call. `KEEP_RUN=1` keeps the run folder.

Each case has its own project, `HOME`, `CLAUDE_CONFIG_DIR`, state root and ledger under `.worktrees/_scratch/live-hooks-claude/`. A pane case runs `horch worker` with a fake herdr, so horch builds the command line. A control case runs `claude` with no horch: it proves that the hostile project works, because a missing marker file proves nothing without it. Each hook writes 1 marker file for its event.

## 2026-12-27

Command: `bash scripts/live/hooks-claude.sh --strict`. It exited 0 in 9 s. macOS (aarch64).

| step | claim it proves | tool version | result | evidence |
|---|---|---|---|---|
| control-project-hooks | the TUI runs the hooks of `.claude/settings.json` in a trusted project | Claude Code 2.1.355 | PASS | markers of `SessionStart`, `UserPromptSubmit`, `PreToolUse`, `PostToolUse` and `Stop` |
| control-disable-all-hooks | `disableAllHooks` of a project switches off the hooks of `--settings` | Claude Code 2.1.355 | PASS | 1 tool call, no marker |
| pane-project-hooks | the hooks of the project do not run in a pane (`crates/horch-core/src/harness/claude.rs`) | Claude Code 2.1.355 | PASS | 1 tool call, no marker of the project |
| pane-settings-hooks | the hooks of `--settings` run in that pane | Claude Code 2.1.355 | PASS | markers of the 5 events |
| pane-project-hooks-line | horch prints 1 line with the reason | Claude Code 2.1.355 | PASS | 1 line |
| pane-disable-all-hooks | `disableAllHooks` of the project does not switch off the hooks of `--settings` in a pane | Claude Code 2.1.355 | PASS | 1 tool call, markers of the 5 events |
| pane-disable-all-hooks-line | horch prints 1 line with the reason | Claude Code 2.1.355 | PASS | 1 line |
| pane-clean-project | a project with no hook setting starts, and the hooks of `--settings` run | Claude Code 2.1.355 | PASS | 1 tool call, markers of the 5 events |
| no-process-left | the check leaves no process | - | PASS | 0 processes name the run folder |
