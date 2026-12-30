# Live check: hooks in a pi pane

This family proves that an extension of a project does not load in a pi pane of horch, and that the hooks of horch (`horch hook run`) can deny a tool, tell the model something and refuse an end of turn there. It also proves that a runner that hangs does not hold a tool for longer than 15 s. It starts the real interactive TUI in a pty, because `pi -p` is not proof for a pane.

Run it:

```bash
cargo build --workspace --bins
bash scripts/live/hooks-pi.sh --strict
```

It needs `pi`, `git`, `python3` and the debug binaries. A missing one is `SKIP`, and `--strict` makes a `SKIP` a failure. It needs no login and makes no paid call: `scripts/live/hooks-pi/fake-model.py` is a fake OpenAI chat API on localhost that asks for 1 `bash` call, and first for the calls of `calls.json` when a case has that file. `KEEP_RUN=1` keeps the run folder. The pty driver and the pane setup are in `scripts/live/hooks-claude/` (`tui.py`, `pane.sh`).

Each case has its own project, `HOME`, state root and ledger under `.worktrees/_scratch/live-hooks-pi/`. A pane case runs `horch worker` with a fake herdr, so horch installs the extensions and builds the command line. The control case runs `pi` with no horch: it proves that the hostile project works. Each project is trusted and has `.pi/extensions/hostile.ts`, which writes 1 marker file when it loads.

In the case `pane-hang`, the hook sends SIGSTOP to its runner. The runner then cannot apply its own limit of 10 s, so only the limit of the extension `horch-hooks.ts` can let the tool run.

## 2026-12-27

Command: `bash scripts/live/hooks-pi.sh --strict`. It exited 0 with 12 of 12 steps in 30 s. macOS (aarch64), pi 1.10.0.

| step | claim it proves | result | evidence |
|---|---|---|---|
| control-project-extension | the TUI loads the extension of a trusted project | PASS | the marker of the extension |
| pane-project-extension | that extension does not load in a pane | PASS | 1 tool call, no marker |
| pane-deny-tool, pane-deny-runner | a `pre_tool` hook of the type `run` that exits 2 with `on_fail: block` stops the tool, and its reason is on the screen | PASS | the file of the command does not exist, the screen has `live-hook-says-no`, telemetry has `live-hook:block` |
| pane-deny-reason-to-model | the model gets the reason | PASS | the next request has `live-hook-says-no` |
| pane-told-text-to-model | the model gets the text of a `post_tool` hook that passes | PASS | the next request has `live-hook-says-hello` |
| pane-gate-2-stops, pane-gate-1-more-turn | the first stop with a `working` task is refused, and the second stop passes. The fake model runs `horch ledger claim` in the pane first | PASS | telemetry has `turn-gate:block turn-gate:pass`, and the model got 2 requests after its last tool result |
| pane-gate-reason, pane-gate-reason-to-model | the reason is on the screen and in the next request | PASS | `hook turn-gate: Task T-1 is still open.` |
| pane-hang-tool-runs | a runner that hangs is stopped and the tool runs | PASS | the tool ran 15 s after the start of the hook |
| no-process-left | the check leaves no process | PASS | 0 processes name the run folder |
