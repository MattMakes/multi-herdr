# 03: Add `horch browser stop`, loopback CDP client, and detached idle-stop `supervise`

<!-- horch-ticket: 1 -->
**Persona:** primary `opus-hardening`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `cargo test -p horch-core --test browser_supervisor && cargo test -p horch --test browser_cli`
**Skills:** `tdd`, `rust-testing`, `rust-error-handling`
**Own:** `crates/horch-core/src/browser/cdp.rs`, `crates/horch-core/src/browser/supervisor.rs`, `crates/horch-core/src/browser/mod.rs`, `crates/horch-core/src/browser/endpoint.rs`, `crates/horch/src/main.rs`, `crates/horch/src/cmd/browser.rs`, `crates/horch-core/tests/browser_supervisor.rs`, `crates/horch/tests/browser_cli.rs`
**Do not touch:** `crates/horch-core/src/browser/exclusive.rs`, `crates/horch-core/src/browser/guard.rs`, `crates/horch-core/src/browser/mcp.rs`, `crates/horch-core/src/taskledger/`, `crates/ui-prop-tester/`, `crates/horch-core/tests/golden_prompts.rs`, `teammates/_base/`, `docs/specs/ticket-format.md`

Spec: `docs/specs/shared-chrome.md` (D2 stop, D3 idle-stop supervisor and self-healing, User Stories 7–15; Test Seams 1–2).

## Goal

Add the minimal loopback CDP client (`Target.getBrowserContexts`, `Browser.close`), operator `horch browser stop`, and the detached idle-stop `horch browser supervise` process with self-healing adoption from `horch browser endpoint`.

## Requirements

- **Minimal loopback CDP client (`cdp.rs`, zero new dependencies)**: Implement an RFC 6455 loopback WebSocket handshake, frame read/write, and JSON-RPC request/response over `std::net::TcpStream` supporting `Target.getBrowserContexts` and `Browser.close` with bounded timeouts and zero new crate dependencies (`scripts/check-deps.sh`).
- **`horch browser stop [--force]`**:
  - Acquire `start.lock` (`DirLock`).
  - Signal the verified supervisor PID with `SIGTERM` (verified with `procid::is_same` so recycled PIDs are never signaled).
  - Close Chrome via loopback CDP `Browser.close` (or `SIGTERM` directly when `--force` is set), wait up to 5 seconds for process-group exit, and escalate to process-group `SIGKILL` on the verified Chrome PID/group (`procid::is_same`).
  - Remove `DevToolsActivePort` and `state.json`, release `start.lock`, and exit 0 idempotently when Chrome is already stopped.
- **Detached idle-stop supervisor (`horch browser supervise`, hidden subcommand, D3)**:
  - Run detached in its own session, hold `supervisor.lock` (`DirLock`, with binary-replacement checks per ADR 0083), and handle `SIGTERM` via an atomic stop flag checked between polls (ADR 0159).
  - Default idle timeout 600 s (`HORCH_BROWSER_IDLE_TIMEOUT_SECS` / `--idle-timeout`) and poll interval 15 s (`HORCH_BROWSER_POLL_MS` for tests).
  - On each poll tick:
    1. Verify Chrome via `DevToolsActivePort` + `/json/version`. If Chrome is gone, acquire `start.lock`, clean stale `DevToolsActivePort` and `state.json` only if still dead, and exit 0.
    2. Check three activity signals: (a) `Target.getBrowserContexts` returns `>= 1` non-default context; (b) `/json/list` reports `> 1` page target, any non-`about:blank` URL, or any attached target; (c) `activity` file was updated within the 60-second startup grace window.
    3. If active, clear `idle_since`. If idle for `>= idle_timeout` (using `clock`), acquire `start.lock`, re-check all three signals, and if still idle stop Chrome cleanly (`Browser.close`, 5 s grace, verified process-group `SIGKILL`), clear `DevToolsActivePort` and `state.json`, and exit 0.
- **Self-healing and `status` enrichment**:
  - Update `endpoint.rs` so both fast and slow paths verify `supervisor.lock` and spawn a replacement detached supervisor if missing or dead, recording supervisor PID/start time in `state.json`.
  - Enrich `horch browser status` (text and `--json`) with supervisor PID/liveness, active browser context count from `Target.getBrowserContexts`, and idle duration vs configured timeout.
- **Zero comments**: Follow ADR 0004. Keep product code changes under ~400 lines.

## Test seam

Uses Test Seam 1 (`RuntimeContext`, pinned `clock` / `HORCH_NOW`, `HORCH_STATE_DIR`) and Test Seam 2 (`BrowserRuntime` fake + in-process loopback mock CDP server). All tests run with 0 real Chrome processes.

## Steps

1. Write failing tests first in `crates/horch-core/tests/browser_supervisor.rs` and `crates/horch/tests/browser_cli.rs` covering:
   - Loopback CDP `Target.getBrowserContexts` and `Browser.close` against an in-process mock WebSocket server.
   - Supervisor idle state machine under pinned/fake clock: active context resets timer, active/attached `/json/list` target resets timer, recent `activity` grace prevents premature stop, idle `>= timeout` re-checks under `start.lock` and stops Chrome cleanly, mid-countdown client arrival aborts stop, `SIGTERM` exits cleanly between polls, dead supervisor is replaced on next `endpoint` call.
   - `horch browser stop`: graceful `Browser.close`, forced `SIGKILL` fallback when Chrome ignores close, `procid::is_same` guard refusing to signal a recycled PID, idempotent exit 0 when already stopped.
   - `horch browser status --json` reporting supervisor state, context count, and idle duration.
2. Implement `crates/horch-core/src/browser/cdp.rs` and `crates/horch-core/src/browser/supervisor.rs`.
3. Wire supervisor adoption and status fields in `crates/horch-core/src/browser/endpoint.rs`, `crates/horch-core/src/browser/mod.rs`, `crates/horch/src/cmd/browser.rs`, and `crates/horch/src/main.rs`.
4. Run the Check command once and verify `scripts/check-deps.sh` passes.

## Out of scope

- `horch browser run-exclusive` (Ticket 06: `exclusive.rs`).
- Chrome process-count guard and watchdog supervisor self-healing pass (Ticket 11: `guard.rs`, `taskledger/watchdog.rs`).
- `horch browser mcp` and teammate MCP entries (Tickets 12–14).
- `ui-prop-tester` crates (Tickets 02, 04, 05) and T-29 files (`crates/ui-prop-tester/tests/browser_driver.rs`, `crates/ui-prop-tester/tests/support/mod.rs`).
- Skill scripts, reference snippets, and docs (Tickets 07–10, 15, 16).
- PR 467 files (`crates/horch-core/tests/golden_prompts.rs`, `teammates/_base/fleet-orchestrator.md`, `teammates/_base/fleet-worker.md`, `docs/specs/ticket-format.md`).

## Done when

The Check passes with 0 real Chrome processes, `scripts/check-deps.sh` passes, and supervisor/stop races are verified under `BrowserRuntime`.
