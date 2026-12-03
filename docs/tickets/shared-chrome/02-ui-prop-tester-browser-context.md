# 02: Add CDP browser-context isolation to `ui-prop-tester` `BrowserDriver`

<!-- horch-ticket: 1 -->
**Persona:** primary `rust-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `cargo test -p ui-prop-tester --test browser_context`
**Skills:** `tdd`, `rust-testing`, `api-contracts`
**Own:** `crates/ui-prop-tester/src/browser/mod.rs`, `crates/ui-prop-tester/src/browser/cdp.rs`, `crates/ui-prop-tester/tests/browser_context.rs`
**Do not touch:** `crates/ui-prop-tester/tests/browser_driver.rs`, `crates/ui-prop-tester/tests/support/mod.rs`, `crates/ui-prop-tester/src/cli.rs`, `crates/ui-prop-tester/src/driver.rs`, `crates/ui-prop-tester/src/commands.rs`, `crates/ui-prop-tester/src/shrink.rs`, `crates/horch-core/`, `crates/horch/`

Spec: `docs/specs/shared-chrome.md` (D4, D5 driver context support, User Stories 17–20; Test Seam 4).

## Goal

Add full CDP browser-context lifecycle and scoping to `ui-prop-tester`'s `BrowserDriver` so any driver attached to a shared browser runs inside its own isolated context (`disposeOnDetach: true`) and cleans up only its own context without disrupting other clients.

## Requirements

- **Isolated context creation (D4, D5)**: Add `browser_context_id: Option<String>` and shared-browser ownership state to `BrowserDriver` (plus a seam constructor/entry point for attaching to a given browser WebSocket URL in shared-context mode so Ticket 04 can plug in `EndpointProvider` cleanly). When opening in shared mode or `test-external --create-target`, call `Target.createBrowserContext` with `{ "disposeOnDetach": true }` and store the returned `browserContextId`.
- **Context-scoped CDP commands**:
  - Pass `"browserContextId": <id>` to `Target.createTarget` (`{ "url": "about:blank", "browserContextId": <id> }`).
  - Pass `"browserContextId": <id>` to `Browser.grantPermissions` for both default local-network permissions and `--chrome-grant-permissions`.
  - Pass `"browserContextId": <id>` to `Browser.setDownloadBehavior`.
- **Safe shared-mode teardown**: On `release` and `Drop`, when a `browser_context_id` was created in shared mode, call `Target.disposeBrowserContext` with `{ "browserContextId": <id> }` and close the WebSocket; never call `Browser.close` and never call global `Browser.setDownloadBehavior({ "behavior": "default" })` without `browserContextId`.
- **Preserve `test-external` in-place mode**: When attaching via `remote_debugger` with `create_target == false`, keep existing in-place attachment behavior without creating or disposing a browser context.
- **Zero comments**: Follow ADR 0004 (no comments in product or test code). Keep product code changes under ~400 lines.

## Test seam

Uses Test Seam 4 (a mock loopback CDP WebSocket server in `crates/ui-prop-tester/tests/browser_context.rs` recording every CDP method and params sent by `BrowserDriver`). All tests run with 0 real Chrome processes.

## Steps

1. Write failing mock-CDP tests first in `crates/ui-prop-tester/tests/browser_context.rs` verifying:
   - Shared-mode open sends `Target.createBrowserContext({ "disposeOnDetach": true })`, passes `browserContextId` to `Target.createTarget`, `Browser.grantPermissions`, and `Browser.setDownloadBehavior`.
   - Shared-mode shutdown/drop sends `Target.disposeBrowserContext({ "browserContextId": <id> })` and sends zero `Browser.close` calls and zero unscoped `Browser.setDownloadBehavior` calls.
   - `test-external` with `create_target == true` creates and disposes an isolated context without calling `Browser.close`.
   - `test-external` with `create_target == false` preserves in-place attachment without calling `Target.createBrowserContext` or `Browser.close`.
2. Add `browser_context_id` tracking and shared-mode open/teardown logic to `crates/ui-prop-tester/src/browser/mod.rs` (and any small helper needed in `crates/ui-prop-tester/src/browser/cdp.rs`).
3. Run the Check command once and verify all tests pass with 0 real Chrome processes.

## Out of scope

- Endpoint resolution (`EndpointProvider`), `--own-chrome`, `HORCH_BROWSER_ENDPOINT`, and Design A standalone fallback (Ticket 04: `endpoint.rs`, `shared_local.rs`, `cli.rs`, `driver.rs`, `commands.rs`, `shrink.rs`).
- Per-process 4-context concurrency semaphore (Ticket 05: `semaphore.rs`).
- T-29 files (`crates/ui-prop-tester/tests/browser_driver.rs`, `crates/ui-prop-tester/tests/support/mod.rs`, deferred to `shared-chrome-later`).
- All `crates/horch-core/`, `crates/horch/`, `skills/`, `teammates/`, and PR 467 files (`crates/horch-core/tests/golden_prompts.rs`, `teammates/_base/fleet-orchestrator.md`, `teammates/_base/fleet-worker.md`, `docs/specs/ticket-format.md`).

## Done when

The Check passes with 0 real Chrome processes, asserting the exact CDP message sequence for shared mode, `test-external --create-target`, and in-place `test-external`.
