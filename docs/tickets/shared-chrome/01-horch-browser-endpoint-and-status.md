# 01: Add `horch browser endpoint` and `status` with `BrowserRuntime`, `start.lock`, and sweep protection

<!-- horch-ticket: 1 -->
**Persona:** primary `opus-hardening`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `cargo test -p horch-core --test browser_endpoint && cargo test -p horch-core --test architecture_doc && cargo test -p horch-core --test arch_scan && cargo test -p horch --test browser_cli`
**Skills:** `tdd`, `rust-testing`, `rust-error-handling`
**Own:** `crates/horch-core/src/browser/mod.rs`, `crates/horch-core/src/browser/http.rs`, `crates/horch-core/src/browser/endpoint.rs`, `crates/horch-core/src/lib.rs`, `crates/horch-core/src/runtime/bins.rs`, `crates/horch-core/src/runtime/context.rs`, `crates/horch-core/src/sweep.rs`, `crates/horch/src/main.rs`, `crates/horch/src/cmd/mod.rs`, `crates/horch/src/cmd/browser.rs`, `docs/architecture.md`, `crates/horch-core/tests/browser_endpoint.rs`, `crates/horch/tests/browser_cli.rs`
**Do not touch:** `crates/horch-core/src/browser/cdp.rs`, `crates/horch-core/src/browser/supervisor.rs`, `crates/horch-core/src/browser/exclusive.rs`, `crates/horch-core/src/browser/guard.rs`, `crates/horch-core/src/browser/mcp.rs`, `crates/ui-prop-tester/`, `crates/horch-core/tests/golden_prompts.rs`, `teammates/_base/`, `docs/specs/ticket-format.md`

Spec: `docs/specs/shared-chrome.md` (D1, D2, User Stories 1–8, 16; Test Seams 1–2).

## Goal

Give the machine one shared headless Google Chrome managed by `horch` under `<state_root>/browser/`, discoverable via `horch browser endpoint` (with double-checked `start.lock` and `/json/version` verification) and inspectable read-only via `horch browser status`, while ensuring `horch` state sweeps never delete the `browser` directory.

## Requirements

- **State layout (D1)**: Store shared-Chrome state under `<state_root>/browser/` (`profile/`, `start.lock`, `state.json`, `activity`, `chrome.log`), honoring `HORCH_STATE_DIR` for full test isolation. Update `crates/horch-core/src/sweep.rs` so state sweeps never remove `<state_root>/browser/`.
- **Runtime environment plumbing (ADR 0004, `arc_05_no_ambient_env_in_core`)**: Read `HORCH_CHROME_BIN`, `HORCH_BROWSER_IDLE_TIMEOUT_SECS`, `HORCH_BROWSER_POLL_MS`, and `HORCH_BROWSER_GUARD_LIMIT` inside `crates/horch-core/src/runtime/` (`bins.rs`, `context.rs`) and pass them via `RuntimeContext`; never call `std::env` in `crates/horch-core/src/browser/`. Resolve Chrome binary from `--chrome` / `HORCH_CHROME_BIN`, then standard macOS/Linux/Windows install paths, then `PATH`.
- **Launch contract (D2, ADR 0005, ADR 0194)**: Launch Chrome detached in its own session/process group with stderr redirected to `chrome.log`, `--headless`, `--remote-debugging-port=0`, `--user-data-dir=<profile>`, `--window-size=1024,768`, `--no-first-run`, `--no-default-browser-check`, `--disable-background-networking`, `--disable-background-timer-throttling`, `--disable-backgrounding-occluded-windows`, `--disable-renderer-backgrounding`, `--disable-component-update`, `--disable-default-apps`, `--disable-sync`, `--disable-extensions`, `--disable-smooth-scrolling`, `--force-color-profile=srgb`, `--disable-features=Translate,MediaRouter,OptimizationHints,AutofillServerCommunication,DialMediaRouteProvider,MacAppCodeSignClone`, `--metrics-recording-only`, `--password-store=basic`, `--use-mock-keychain`, `--mute-audio`, and `about:blank`.
- **`BrowserRuntime` seam and loopback HTTP (Test Seam 2, zero new dependencies)**: Implement `DevToolsActivePort` parsing and bounded loopback HTTP GET (`/json/version`, `/json/list`) directly over `std::net::TcpStream` with zero new dependencies (`scripts/check-deps.sh`). Define a narrow `BrowserRuntime` trait separating lock/state orchestration from real OS process spawning and loopback sockets.
- **`horch browser endpoint [--json] [--chrome <PATH>] [--idle-timeout <SECS>]`**:
  - Fast path (lock-free): parse `DevToolsActivePort`, verify `http://127.0.0.1:<port>/json/version` returns a matching `webSocketDebuggerUrl`, touch `activity` atomically, and return the WebSocket URL (or JSON with `--json`).
  - Slow path: acquire `start.lock` (`DirLock`, ADR 0070), re-check `DevToolsActivePort` + `/json/version`, delete any stale `DevToolsActivePort` before spawning, poll up to 15 s per attempt (up to 3 attempts on startup hang per ADR 0194), recover once on Chrome exit code 21 by re-reading and verifying `DevToolsActivePort`, write `state.json` atomically (PID, OS start time via `procid`, port, WebSocket URL, profile path, launch timestamp via `clock`), touch `activity`, release `start.lock`, and print the URL or JSON.
- **`horch browser status [--json]`**: Read-only; never acquires `start.lock` to launch and never starts Chrome. Reports running state, Chrome PID and liveness, HTTP/WebSocket URLs, profile path, and page target count from `/json/list` when alive (supervisor, context count, idle duration, and guard fields default/placeholder cleanly for Tickets 03 and 11 to populate).
- **Architecture doc rows**: Add the `browser` row to `horch-core modules` and `browser.rs` row to `The CLI layer` in `docs/architecture.md` so `architecture_doc` stays green.
- **Zero comments**: Follow ADR 0004 (no comments in product or test code). Keep product code changes under ~400 lines.

## Test seam

Uses Test Seam 1 (`RuntimeContext` + `MapEnv` + `HORCH_STATE_DIR` + pinned `clock`) and Test Seam 2 (`BrowserRuntime` trait backed by an in-process fake + loopback mock HTTP server). All tests run with 0 real Chrome processes.

## Steps

1. Write failing tests first in `crates/horch-core/tests/browser_endpoint.rs` and `crates/horch/tests/browser_cli.rs` covering:
   - `DevToolsActivePort` parsing and `/json/version` verification (fresh valid file, stale dead port, stale port reused by non-Chrome HTTP server, mismatched WebSocket path).
   - Concurrent `endpoint` calls serialized under `start.lock` producing exactly 1 launch; exit-code-21 recovery re-reading the live `DevToolsActivePort`; stale `DevToolsActivePort` deletion before spawn.
   - `status` read-only behavior when stopped and when running (human text and `--json`), never creating `start.lock` or spawning Chrome.
   - State sweep regression test proving `sweep` never removes `<state_root>/browser/`.
2. Add browser runtime env configuration in `crates/horch-core/src/runtime/bins.rs` and `crates/horch-core/src/runtime/context.rs`.
3. Implement `crates/horch-core/src/browser/mod.rs`, `crates/horch-core/src/browser/http.rs`, and `crates/horch-core/src/browser/endpoint.rs`, export `pub mod browser;` in `crates/horch-core/src/lib.rs`, and protect `browser/` in `crates/horch-core/src/sweep.rs`.
4. Wire `horch browser endpoint` and `horch browser status` in `crates/horch/src/cmd/browser.rs`, `crates/horch/src/cmd/mod.rs`, and `crates/horch/src/main.rs`, and add the table rows in `docs/architecture.md`.
5. Run the Check command once (never two copies at once) and verify `scripts/check-deps.sh` passes.

## Out of scope

- `horch browser stop`, loopback CDP WebSocket client, and detached `horch browser supervise` (Ticket 03: `cdp.rs`, `supervisor.rs`).
- `horch browser run-exclusive` (Ticket 06: `exclusive.rs`).
- Chrome process-count guard and watchdog integration (Ticket 11: `guard.rs`, `taskledger/watchdog.rs`).
- `horch browser mcp` and teammate MCP entries (Tickets 12–14: `mcp.rs`, `harness/claude.rs`, `teammates/`).
- `ui-prop-tester` driver, shared mode, and semaphore (Tickets 02, 04, 05) and T-29 test files (`crates/ui-prop-tester/tests/browser_driver.rs`, `crates/ui-prop-tester/tests/support/mod.rs`).
- Skill scripts and reference snippets (Tickets 07–10, 15).
- PR 467 files (`crates/horch-core/tests/golden_prompts.rs`, `teammates/_base/fleet-orchestrator.md`, `teammates/_base/fleet-worker.md`, `docs/specs/ticket-format.md`).
- Full shared-Chrome narrative section in `docs/architecture.md` and `CHANGELOG.md` entry (Ticket 16).

## Done when

The Check passes with 0 real Chrome processes, `scripts/check-deps.sh` passes, and no code comments are introduced.
