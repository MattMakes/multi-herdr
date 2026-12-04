# 06: Add `horch browser run-exclusive` command and `--hold` lock mode

<!-- horch-ticket: 1 -->
**Persona:** primary `opus-hardening`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `cargo test -p horch --test browser_exclusive`
**Skills:** `tdd`, `rust-testing`, `rust-error-handling`
**Own:** `crates/horch-core/src/browser/exclusive.rs`, `crates/horch-core/src/browser/mod.rs`, `crates/horch/src/main.rs`, `crates/horch/src/cmd/browser.rs`, `crates/horch/tests/browser_exclusive.rs`
**Do not touch:** `crates/horch-core/src/browser/guard.rs`, `crates/horch-core/src/browser/mcp.rs`, `crates/horch-core/src/taskledger/`, `crates/ui-prop-tester/`, `skills/`, `teammates/`, `crates/horch-core/tests/golden_prompts.rs`, `docs/specs/ticket-format.md`

Spec: `docs/specs/shared-chrome.md` (D8 `horch browser run-exclusive`, User Stories 32–35; Test Seams 1–2).

## Goal

Provide a machine-wide exclusive lock command (`horch browser run-exclusive`) backed by `<state_root>/browser/exclusive.lock` so dedicated-Chrome skill scripts and one-shot screenshot/PDF commands are serialized to at most 1 dedicated Chrome at a time across the host.

## Requirements

- **Cross-process lock (`exclusive.rs`, ADR 0070, ADR 0159)**:
  - Back `horch browser run-exclusive` with `DirLock` at `<state_root>/browser/exclusive.lock` (honoring `HORCH_STATE_DIR`).
  - Use PID + OS process start-time liveness checking (`procid`) so live long-running video renders are never prematurely broken while crashed or `SIGKILL`-terminated holders are broken immediately.
- **Command mode (`horch browser run-exclusive -- <command...>`)**:
  - Acquire `exclusive.lock`, spawn `<command...>` inheriting/forwarding stdio, forward `SIGTERM` and `SIGINT` to the child process (or its process group), wait for child exit, release `exclusive.lock`, and exit with the child's exit code (rejecting an empty command when `--hold` is not set).
- **Hold mode (`horch browser run-exclusive --hold`)**:
  - Acquire `exclusive.lock`, write `ACQUIRED\n` and flush stdout, block until stdin reaches EOF or `SIGTERM`/`SIGINT` arrives, release `exclusive.lock`, and exit 0.
  - Because stdin EOF triggers immediate release, if a calling script is killed with `SIGKILL`, the kernel closes the pipe and `horch browser run-exclusive --hold` releases `exclusive.lock` immediately.
- **CLI wiring**: Add `run-exclusive` subcommand under `horch browser` in `crates/horch/src/main.rs` and `crates/horch/src/cmd/browser.rs`. Do not add `horch browser run-exclusive` to Codex execpolicy `allow` (ADR 0142).
- **Zero comments**: Follow ADR 0004. Keep product code changes under ~400 lines.

## Test seam

Uses Test Seam 1 (`HORCH_STATE_DIR` isolated temporary state root and real `horch` binary subprocesses running lightweight shell/sleep/stdio helper commands). All tests run with 0 real Chrome processes.

## Steps

1. Write failing integration tests first in `crates/horch/tests/browser_exclusive.rs` verifying:
   - Two concurrent `horch browser run-exclusive -- <cmd>` processes run strictly serialized (no timestamp overlap) and forward non-zero child exit codes.
   - `horch browser run-exclusive --hold` prints `ACQUIRED\n`, blocks a second `--hold` or `-- <cmd>` caller until the first holder's stdin closes (EOF), and then lets the second caller acquire immediately.
   - Sending `SIGTERM` to a `--hold` process releases `exclusive.lock` and exits 0; a stale lock from a dead PID is broken cleanly.
2. Implement `crates/horch-core/src/browser/exclusive.rs` and export it in `crates/horch-core/src/browser/mod.rs`.
3. Wire `horch browser run-exclusive` in `crates/horch/src/main.rs` and `crates/horch/src/cmd/browser.rs`.
4. Run the Check command once and verify `scripts/check-deps.sh` passes.

## Out of scope

- Skill script updates (`materials.mjs`, `capture.mjs`, `render_frames.mjs`, `text_audit.mjs`, `check_page.py`, `test_starter_page.py`, video skill docs — Tickets 07–10).
- Chrome process-count guard and watchdog integration (Ticket 11).
- `horch browser mcp` and teammate MCP entries (Tickets 12–14).
- `ui-prop-tester` crates (Tickets 02, 04, 05) and T-29 files (`crates/ui-prop-tester/tests/browser_driver.rs`, `crates/ui-prop-tester/tests/support/mod.rs`).
- PR 467 files (`crates/horch-core/tests/golden_prompts.rs`, `teammates/_base/fleet-orchestrator.md`, `teammates/_base/fleet-worker.md`, `docs/specs/ticket-format.md`).

## Done when

The Check passes with 0 real Chrome processes, proving serialized command execution, exit-code forwarding, `--hold` `ACQUIRED` / stdin-EOF release, and stale-lock recovery.
