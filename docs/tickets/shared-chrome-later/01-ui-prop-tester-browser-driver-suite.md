# 01: Run `ui-prop-tester` `browser_driver` suite on shared Chrome and serialize `ExternalChrome`

<!-- horch-ticket: 1 -->
**Persona:** primary `rust-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `cargo test -p ui-prop-tester --test browser_driver`
**Skills:** `tdd`, `rust-testing`
**Own:** `crates/ui-prop-tester/tests/browser_driver.rs`, `crates/ui-prop-tester/tests/support/mod.rs`
**Do not touch:** `crates/ui-prop-tester/src/`, `crates/horch-core/`, `crates/horch/`, `skills/`, `teammates/`, `docs/specs/ticket-format.md`

Spec: `docs/specs/shared-chrome.md` (D5, D6 `ExternalChrome` serialization, User Stories 17–27; Test Seam 4; Further Notes — T-29 Blocker Constraint).

## Goal

Waits for: task `T-29` of run `telemetry-ui` to land on `main`, and tickets `01`, `02`, `04`, and `05` of `docs/tickets/shared-chrome/MAP.md`.

Run all 46 real-Chrome `browser_driver` integration tests against the single shared Chrome with isolated contexts, serialize the 2 `ExternalChrome` (`test-external`) tests behind a limit of 1 dedicated test Chrome at a time, and assert that peak fleet Chrome main-process count stays bounded (`<= 3`) across the suite run.

## Requirements

- **Shared-Chrome real-browser integration (Test Seam 4)**:
  - Ensure all 46 tests in `crates/ui-prop-tester/tests/browser_driver.rs` (including cookies, permissions, downloads, virtual time, `bfcache`, device scale, coverage, and headers) run cleanly against the single shared Chrome using isolated CDP contexts and the 4-context in-process semaphore (gated by the existing Chrome availability / `UI_PROP_TESTER_BROWSER_TESTS` check).
  - Verify real cross-context cookie isolation, per-context permission grants, per-context download directories, and `disposeOnDetach` cleanup when a client disconnects abruptly.
- **Serialize `ExternalChrome` tests (D6)**:
  - In `crates/ui-prop-tester/tests/support/mod.rs`, guard `ExternalChrome` creation with a process-wide mutex/semaphore of capacity 1 so the 2 `test-external` tests never launch 2 dedicated test Chromes concurrently alongside the shared Chrome (keeping total simultaneous Chrome instances `<= 2`).
- **Peak fleet Chrome count check**:
  - Add a test assertion verifying that concurrent `browser_driver` execution keeps fleet Chrome main-process count `<= 3` and leaves no leaked contexts or orphaned Chromes on teardown.
- **Zero comments**: Follow ADR 0004 (no comments in test code). Keep changes under ~400 lines.

## Test seam

Uses Test Seam 4 (real single-Chrome integration suite in `crates/ui-prop-tester/tests/browser_driver.rs` and `crates/ui-prop-tester/tests/support/mod.rs`, running at most 1 shared Chrome plus at most 1 serialized `ExternalChrome` at a time).

## Steps

1. Confirm task `T-29` of run `telemetry-ui` and `shared-chrome` tickets `01`, `02`, `04`, and `05` are on the base branch before editing.
2. Add failing tests first in `crates/ui-prop-tester/tests/browser_driver.rs` asserting cross-context cookie isolation on the shared Chrome, `disposeOnDetach` cleanup, serialized `ExternalChrome` concurrency (`<= 1` active external Chrome), and bounded fleet Chrome main-process count (`<= 3`).
3. Update `crates/ui-prop-tester/tests/support/mod.rs` to serialize `ExternalChrome` behind a capacity-1 guard and align test helpers with shared-Chrome default mode.
4. Run the Check command once (never two copies at once).

## Out of scope

- Product code in `crates/ui-prop-tester/src/` (covered by `shared-chrome` tickets `02`, `04`, `05`).
- `horch browser` implementation, skill scripts, teammate MCP entries, and reference snippets (`shared-chrome` tickets `01`, `03`, `06`–`16`).
- PR 467 files (`crates/horch-core/tests/golden_prompts.rs`, `teammates/_base/fleet-orchestrator.md`, `teammates/_base/fleet-worker.md`, `docs/specs/ticket-format.md`) and Ticket `02` of `shared-chrome-later`.

## Done when

`cargo test -p ui-prop-tester --test browser_driver` passes using at most 2 concurrent Chrome instances (1 shared + 1 serialized `ExternalChrome`), proving real CDP isolation and bounded process count.
