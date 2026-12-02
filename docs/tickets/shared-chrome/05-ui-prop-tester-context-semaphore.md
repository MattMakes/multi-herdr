# 05: Bound `ui-prop-tester` open browser contexts per process to 4

<!-- horch-ticket: 1 -->
**Persona:** primary `rust-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `cargo test -p ui-prop-tester --test browser_semaphore`
**Skills:** `tdd`, `rust-testing`
**Own:** `crates/ui-prop-tester/src/browser/semaphore.rs`, `crates/ui-prop-tester/src/browser/mod.rs`, `crates/ui-prop-tester/tests/browser_semaphore.rs`
**Do not touch:** `crates/ui-prop-tester/tests/browser_driver.rs`, `crates/ui-prop-tester/tests/support/mod.rs`, `crates/ui-prop-tester/src/browser/endpoint.rs`, `crates/ui-prop-tester/src/browser/shared_local.rs`, `crates/horch-core/`, `crates/horch/`, `crates/horch-core/tests/golden_prompts.rs`, `teammates/_base/`, `docs/specs/ticket-format.md`

Spec: `docs/specs/shared-chrome.md` (D6 per-process concurrency limit, User Stories 25–27; Test Seam 4).

## Goal

Bound simultaneous open browser contexts inside any single `ui-prop-tester` process to 4 by default (configurable via `UI_PROP_TESTER_MAX_CONTEXTS`), acquiring the permit before launch/connect timers start and releasing it only after `Target.disposeBrowserContext` finishes.

## Requirements

- **Counting semaphore (`semaphore.rs`, D6)**:
  - Implement a lightweight standard-library counting semaphore (`Mutex` + `Condvar`) with an RAII `ContextPermit` guard.
  - Default process-wide limit is `4`, overridable via `UI_PROP_TESTER_MAX_CONTEXTS` (clamped to `>= 1` or rejecting invalid/zero values cleanly).
  - Expose an injectable semaphore constructor/parameter for deterministic concurrency tests without mutating global state.
- **Permit lifecycle in `BrowserDriver` (`browser/mod.rs`)**:
  - Acquire the `ContextPermit` **before** starting Chrome launch or CDP connect timers and **before** calling `Target.createBrowserContext`, so time spent queued for a permit never causes false launch/connect timeouts.
  - Store `Option<ContextPermit>` on `BrowserDriver` so it stays held for the full lifetime of the context.
  - In `release` and `Drop`, drop the `ContextPermit` **only after** `Target.disposeBrowserContext` (and socket close) has completed, guaranteeing concurrent live contexts never exceed the limit.
- **Zero comments**: Follow ADR 0004. Keep product code changes under ~400 lines.

## Test seam

Uses Test Seam 4 (in-process `ContextSemaphore` + mock loopback CDP server in `crates/ui-prop-tester/tests/browser_semaphore.rs`). All tests run with 0 real Chrome processes.

## Steps

1. Write failing tests first in `crates/ui-prop-tester/tests/browser_semaphore.rs` verifying:
   - 32 concurrent worker threads opening and closing drivers against the mock loopback CDP server peak at `<= 4` simultaneous open contexts (and respect a custom limit such as `2`).
   - Time spent waiting for a permit does not count against or trigger a short connect timeout.
   - The permit is released strictly after the mock CDP server observes `Target.disposeBrowserContext` (using a barrier/channel on `Target.disposeBrowserContext` to prove a waiting thread does not acquire the permit before disposal completes).
2. Implement `crates/ui-prop-tester/src/browser/semaphore.rs`.
3. Wire `ContextPermit` acquisition and post-disposal release into `crates/ui-prop-tester/src/browser/mod.rs`.
4. Run the Check command once.

## Out of scope

- Driver CDP context creation/scoping (Ticket 02) and endpoint resolution / `--own-chrome` / Design A fallback (Ticket 04).
- T-29 files (`crates/ui-prop-tester/tests/browser_driver.rs`, `crates/ui-prop-tester/tests/support/mod.rs`, deferred to `shared-chrome-later`).
- All `crates/horch-core/`, `crates/horch/`, `skills/`, `teammates/`, and PR 467 files (`crates/horch-core/tests/golden_prompts.rs`, `teammates/_base/fleet-orchestrator.md`, `teammates/_base/fleet-worker.md`, `docs/specs/ticket-format.md`).

## Done when

The Check passes with 0 real Chrome processes, proving peak open contexts stay `<= 4` across 32 threads, wait time does not trip connect timeouts, and release happens strictly after `Target.disposeBrowserContext`.
