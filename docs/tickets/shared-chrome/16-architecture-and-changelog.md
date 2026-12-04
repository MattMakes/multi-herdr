# 16: Document shared Chrome state in `docs/architecture.md` and add `CHANGELOG.md` entry

<!-- horch-ticket: 1 -->
**Persona:** primary `sonnet-feature`, fallback `opus` · **Parallel:** yes
**Kind:** docs
**Review:** none
**Check:** `cargo test -p horch-core --test architecture_doc`
**Own:** `CHANGELOG.md`, `docs/architecture.md`
**Do not touch:** `crates/`, `skills/`, `teammates/`, `docs/specs/ticket-format.md`

Spec: `docs/specs/shared-chrome.md` (D1–D9 overview, User Stories 1–39; R11).

## Goal

Add the `## Unreleased` entry in `CHANGELOG.md` for the shared headless Chrome implementation and add a section in `docs/architecture.md` explaining where the shared Chrome state lives and how operators check it with `horch browser status`.

## Requirements

- **`docs/architecture.md` (R11)**:
  - Add a row to the `## Where state lives` table for `<state root>/browser/` (referencing `browser/` state layout) and add a concise section describing what lives in `<state root>/browser/` (`profile/`, `start.lock`, `supervisor.lock`, `exclusive.lock`, `state.json`, `activity`, `chrome.log`, `supervisor.log`), noting that `HORCH_STATE_DIR` isolates tests and state sweeps leave `browser/` untouched, and showing how to check browser health and fleet Chrome counts with `horch browser status` (and `horch browser status --json`) and shut it down on demand with `horch browser stop`.
  - Keep all `horch-core modules` and `The CLI layer` rows intact so `architecture_doc` passes.
- **`CHANGELOG.md` (R11)**:
  - Add a clear, concise bullet under `## Unreleased` describing the machine-wide shared headless Chrome (`horch browser endpoint`, `status`, `stop`, `run-exclusive`, `mcp`), idle-stop supervisor, `ui-prop-tester` shared mode with 4-context limit and Design A fallback, serialized video/design skill scripts, and the watchdog fleet-Chrome process-count guard.

## Test seam

Uses the existing `crates/horch-core/tests/architecture_doc.rs` contract test verifying `docs/architecture.md` lists every `horch-core` module and `horch` CLI file with 0 real Chrome processes.

## Steps

1. Read `docs/architecture.md` (`## Where state lives`) and `CHANGELOG.md` (`## Unreleased`), and verify the current state of `crates/horch-core/src/browser/` and `crates/horch/src/cmd/browser.rs`.
2. Add the shared Chrome state row and section (where state lives and how to check it with `horch browser status`) to `docs/architecture.md`.
3. Add the `## Unreleased` summary entry to `CHANGELOG.md`.
4. Run the Check command once.

## Out of scope

- All code, script, and teammate edits (Tickets 01–15).
- T-29 files (`crates/ui-prop-tester/tests/browser_driver.rs`, `crates/ui-prop-tester/tests/support/mod.rs`, deferred to `shared-chrome-later`).
- PR 467 files (`crates/horch-core/tests/golden_prompts.rs`, `teammates/_base/fleet-orchestrator.md`, `teammates/_base/fleet-worker.md`, `docs/specs/ticket-format.md`, deferred to `shared-chrome-later`).

## Done when

`docs/architecture.md` documents where shared Chrome state lives and how to inspect it with `horch browser status`, `CHANGELOG.md` has the `## Unreleased` entry, and the Check passes.
