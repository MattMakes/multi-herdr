# 11: Add Chrome process-count guard and supervisor self-healing to `status` and watchdog

<!-- horch-ticket: 1 -->
**Persona:** primary `rust-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `cargo test -p horch-core --test browser_guard && cargo test -p horch-core -- watchdog`
**Skills:** `tdd`, `rust-testing`, `rust-error-handling`
**Own:** `crates/horch-core/src/browser/guard.rs`, `crates/horch-core/src/browser/mod.rs`, `crates/horch-core/src/browser/endpoint.rs`, `crates/horch-core/src/taskledger/watchdog.rs`, `crates/horch-core/src/taskledger/outbox.rs`, `crates/horch/src/cmd/taskledger_watch.rs`, `crates/horch-core/tests/browser_guard.rs`
**Do not touch:** `crates/horch-core/src/browser/mcp.rs`, `crates/horch-core/src/harness/`, `crates/horch/src/main.rs`, `crates/horch/src/cmd/browser.rs`, `crates/ui-prop-tester/`, `skills/`, `teammates/`, `crates/horch-core/tests/golden_prompts.rs`, `docs/specs/ticket-format.md`

Spec: `docs/specs/shared-chrome.md` (D3 watchdog defense-in-depth self-healing, D9 Chrome process-count guard, User Stories 7, 15, 37–39; Test Seams 2–3).

## Goal

Detect runaway fleet Chrome main processes during task-ledger watchdog passes (sending one deduplicated `NOTE` to the orchestrator when the count exceeds the limit, never killing processes), show the fleet Chrome breakdown in `horch browser status`, and adopt an unsupervised live shared Chrome during watchdog passes.

## Requirements

- **Read-only Chrome process scanner (`guard.rs`, D9)**:
  - List running processes (via `ps` on Unix behind an injectable process-list source trait/closure for 0-Chrome tests).
  - Exclude Chrome helper processes whose command line contains `--type=`.
  - Match Chrome main processes whose `--user-data-dir` contains any known fleet profile pattern: the shared Chrome profile directory, `ui-prop-tester-profile-`, `cap-chrome-`, `materials-chrome-`, `video-render-chrome-`, `video-qa-text-audit-chrome-`, `ms-playwright/mcp-`, and `chrome-devtools-mcp/chrome-profile`.
  - Catch both live and PID-1 orphaned fleet Chromes while ignoring the operator's personal Chrome profile.
  - Return total count and breakdown by profile family.
- **Guard threshold, deduplication, and re-arming (D9)**:
  - Default limit is `3`, overridable via `HORCH_BROWSER_GUARD_LIMIT` (plumbed via `RuntimeContext`).
  - When `count > limit` and the guard is armed: emit exactly **1** `NOTE` via the task-ledger outbox to the active run's orchestrator summarizing total count, limit, breakdown by profile family, and pointing to `horch browser status`; mark the guard disarmed.
  - While `count > limit` on subsequent watchdog passes, emit 0 additional `NOTE`s.
  - When a pass observes `count <= limit`, re-arm the guard so a future independent spike emits a fresh `NOTE`.
  - The guard **never** kills any process.
- **`horch browser status` breakdown**: Populate the fleet Chrome main-process count and profile-family breakdown in `endpoint.rs` (`status` text and `--json`).
- **Watchdog defense-in-depth supervisor self-healing (D3)**: On each watchdog pass in `taskledger/watchdog.rs` / `cmd/taskledger_watch.rs`, if a live shared Chrome exists with no live supervisor (`supervisor.lock` missing or stale), spawn a replacement detached supervisor.
- **Zero comments**: Follow ADR 0004. Keep product code changes under ~400 lines.

## Test seam

Uses Test Seam 2 (`BrowserRuntime`) and Test Seam 3 (Watchdog `Observer` + injectable process-list source + existing outbox assertions). All tests run with 0 real Chrome processes.

## Steps

1. Write failing tests first in `crates/horch-core/tests/browser_guard.rs` covering:
   - Process-line parser excluding `--type=` helpers, matching all 8 fleet profile families, catching PID-1 orphans, and ignoring personal Chrome profiles.
   - Watchdog guard integration: `count <= limit` sends 0 `NOTE`s; `count > limit` sends exactly 1 `NOTE` with breakdown and `horch browser status` reference; consecutive passes above limit send 0 additional `NOTE`s; dropping to `<= limit` re-arms so a second excursion sends a new `NOTE`; zero processes are signaled or killed.
   - Watchdog pass triggering replacement supervisor spawn when a live shared Chrome has no live supervisor.
2. Implement `crates/horch-core/src/browser/guard.rs` and populate the breakdown in `crates/horch-core/src/browser/endpoint.rs` and `crates/horch-core/src/browser/mod.rs`.
3. Wire the guard and supervisor self-healing check into `crates/horch-core/src/taskledger/watchdog.rs`, `crates/horch-core/src/taskledger/outbox.rs`, and `crates/horch/src/cmd/taskledger_watch.rs`.
4. Run the Check command once.

## Out of scope

- `horch browser mcp` wrapper and restart behavior (Tickets 12–13: `mcp.rs`, `harness/claude.rs`).
- Teammate MCP entries and launch oracles (Ticket 14).
- `ui-prop-tester` crates (Tickets 02, 04, 05) and T-29 files (`crates/ui-prop-tester/tests/browser_driver.rs`, `crates/ui-prop-tester/tests/support/mod.rs`).
- Skill scripts, reference snippets, and docs (Tickets 07–10, 15, 16).
- PR 467 files (`crates/horch-core/tests/golden_prompts.rs`, `teammates/_base/fleet-orchestrator.md`, `teammates/_base/fleet-worker.md`, `docs/specs/ticket-format.md`).

## Done when

The Check passes with 0 real Chrome processes, proving accurate fleet-Chrome classification, one-shot deduplicated watchdog `NOTE` emission with re-arming, and watchdog supervisor self-healing.
