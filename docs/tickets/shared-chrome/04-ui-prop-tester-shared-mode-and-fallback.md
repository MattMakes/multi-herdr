# 04: Add `ui-prop-tester` shared mode, `--own-chrome`, and Design A standalone fallback

<!-- horch-ticket: 1 -->
**Persona:** primary `rust-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `cargo test -p ui-prop-tester --test browser_endpoint`
**Skills:** `tdd`, `rust-testing`, `api-contracts`
**Own:** `crates/ui-prop-tester/src/browser/endpoint.rs`, `crates/ui-prop-tester/src/browser/shared_local.rs`, `crates/ui-prop-tester/src/browser/mod.rs`, `crates/ui-prop-tester/src/browser/process.rs`, `crates/ui-prop-tester/src/driver.rs`, `crates/ui-prop-tester/src/cli.rs`, `crates/ui-prop-tester/src/commands.rs`, `crates/ui-prop-tester/src/shrink.rs`, `crates/ui-prop-tester/tests/browser_endpoint.rs`
**Do not touch:** `crates/ui-prop-tester/tests/browser_driver.rs`, `crates/ui-prop-tester/tests/support/mod.rs`, `crates/ui-prop-tester/src/browser/semaphore.rs`, `crates/horch-core/`, `crates/horch/`, `crates/horch-core/tests/golden_prompts.rs`, `teammates/_base/`, `docs/specs/ticket-format.md`

Spec: `docs/specs/shared-chrome.md` (D5 default shared mode, `--own-chrome`, endpoint resolution, Design A standalone fallback; User Stories 21–24; Test Seam 4).

## Goal

Make `ui-prop-tester` attach to the shared Chrome by default across `browser test`, `browser fuzz`, `browser shrink`, and library callers, add `--own-chrome` (`UI_PROP_TESTER_OWN_CHROME=1`), and provide a clean Design A process-local single-Chrome fallback when `horch` is not installed.

## Requirements

- **CLI and config flags (D5)**:
  - Add `--own-chrome` (with `env = "UI_PROP_TESTER_OWN_CHROME"`) to `ChromeArgs` and `ShrinkArgs` in `crates/ui-prop-tester/src/cli.rs`.
  - Add `#[serde(default)] pub own_chrome: bool` to `BrowserConfig` in `crates/ui-prop-tester/src/driver.rs` so existing recorded traces deserialize cleanly.
  - Ensure `browser shrink` defaults to shared Chrome when replaying a browser trace unless `--own-chrome` is passed on `ShrinkArgs`.
  - When the operator explicitly passes `--chrome <FILE>` without `--own-chrome`, route to the process-local shared Chrome launched with that binary so the explicit binary override is honored.
- **`EndpointProvider` seam and resolution order (`endpoint.rs`, Test Seam 4)**:
  1. If `remote_debugger` is set (`test-external`), connect directly to that URL without calling `horch`.
  2. Else if `own_chrome` is true, launch a dedicated `ChromeProcess` owned by that driver.
  3. Else if `chrome` was explicitly set, use the Design A process-local shared Chrome with that binary.
  4. Else if `HORCH_BROWSER_ENDPOINT` is set, verify and connect to that WebSocket URL in shared mode.
  5. Else invoke `horch browser endpoint` (unless `UI_PROP_TESTER_NO_HORCH=1`). If `horch` succeeds, connect in shared mode. If `horch` is installed and returns a non-zero exit status, surface that error instead of hiding it.
  6. If `horch` is not found (`ErrorKind::NotFound`) or `UI_PROP_TESTER_NO_HORCH=1`, fall back to Design A (`shared_local.rs`).
- **Design A process-local shared Chrome (`shared_local.rs`)**:
  - Launch at most one headless `ChromeProcess` for the entire `ui-prop-tester` process, share its WebSocket URL across all drivers in that process (relaunching if it dies), and shut it down cleanly via an explicit command-level RAII guard in `crates/ui-prop-tester/src/commands.rs` plus a registered process-exit (`atexit`) cleanup handler for test binaries where Rust `static` values are not dropped.
- **Zero comments**: Follow ADR 0004. Keep product code changes under ~400 lines.

## Test seam

Uses Test Seam 4 (`EndpointProvider` trait with mock loopback CDP server and fake `horch` executable stubs). Unit/contract tests use 0 real Chromes; an optional Chrome-gated test for Design A launches at most 1 Chrome process.

## Steps

1. Write failing tests first in `crates/ui-prop-tester/tests/browser_endpoint.rs` covering:
   - `test-external` bypassing `horch browser endpoint`.
   - `--own-chrome` and `UI_PROP_TESTER_OWN_CHROME=1` parsing on `browser test`, `browser fuzz`, and `browser shrink` (and `BrowserConfig` backward-compatible JSON deserialization).
   - `HORCH_BROWSER_ENDPOINT` override connecting in shared mode.
   - `horch browser endpoint` invocation via fake `horch` stub (success path + non-zero failure surfacing).
   - `UI_PROP_TESTER_NO_HORCH=1` and missing-`horch` (`NotFound`) fallback to Design A sharing 1 process-local browser across multiple drivers and cleaning up on guard drop.
   - Explicit `--chrome <FILE>` selecting process-local shared Chrome with that binary.
2. Implement `crates/ui-prop-tester/src/browser/endpoint.rs` and `crates/ui-prop-tester/src/browser/shared_local.rs`.
3. Wire `EndpointProvider`, `--own-chrome`, and the command-level RAII guard in `driver.rs`, `cli.rs`, `commands.rs`, `shrink.rs`, `browser/process.rs`, and `browser/mod.rs`.
4. Run the Check command once (never two copies at once).

## Out of scope

- In-process 4-context concurrency semaphore (Ticket 05: `semaphore.rs`).
- T-29 files (`crates/ui-prop-tester/tests/browser_driver.rs`, `crates/ui-prop-tester/tests/support/mod.rs`, deferred to `shared-chrome-later`).
- All `crates/horch-core/`, `crates/horch/`, `skills/`, `teammates/`, and PR 467 files (`crates/horch-core/tests/golden_prompts.rs`, `teammates/_base/fleet-orchestrator.md`, `teammates/_base/fleet-worker.md`, `docs/specs/ticket-format.md`).

## Done when

The Check passes with <= 1 Chrome process, proving all 6 endpoint resolution branches, error surfacing, `--own-chrome` on test/fuzz/shrink, and Design A cleanup.
