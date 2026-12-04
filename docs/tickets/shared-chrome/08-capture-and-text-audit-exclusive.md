# 08: Serialize dedicated Chrome and add signal cleanup in `capture.mjs` and `text_audit.mjs`

<!-- horch-ticket: 1 -->
**Persona:** primary `backend-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** none
**Check:** `node skills/video-capture/scripts/capture.mjs --self-test && node skills/video-qa/scripts/text_audit.mjs --self-test`
**Skills:** `tdd`
**Own:** `skills/video-capture/scripts/capture.mjs`, `skills/video-qa/scripts/text_audit.mjs`
**Do not touch:** `skills/video-capture/scripts/materials.mjs`, `skills/video-render/scripts/render_frames.mjs`, `skills/one-page-design/`, `crates/`, `teammates/`, `docs/specs/ticket-format.md`

Spec: `docs/specs/shared-chrome.md` (D8 L6 `capture.mjs` and L9 `text_audit.mjs`, User Stories 32–34; Test Seam 5).

## Goal

Serialize the dedicated headless Chrome launches in `capture.mjs` (L6) and `text_audit.mjs` (L9) behind `horch browser run-exclusive --hold`, start each script's Chrome startup timeout only after receiving `ACQUIRED`, and add `SIGTERM`/`SIGINT` cleanup so neither script can leave orphaned Chromes under PID 1.

## Requirements

- **Keep required rendering flags**:
  - `capture.mjs` retains `--disable-lcd-text`, `--font-render-hinting=none`, `--hide-scrollbars`, and `--disable-features=MacAppCodeSignClone` on its dedicated Chrome.
  - `text_audit.mjs` retains `--disable-gpu`, `--force-device-scale-factor=1`, `--font-render-hinting=none`, `--hide-scrollbars`, `--window-size=1920,1920`, and `--disable-features=MacAppCodeSignClone` on its dedicated Chrome.
- **Exclusive lock acquisition (`horch browser run-exclusive --hold`)**:
  - Before spawning Chrome (and **before** starting the 15-second Chrome startup timeout), spawn `horch browser run-exclusive --hold` with piped stdin/stdout and wait for `ACQUIRED\n` on stdout. If `horch` is not installed (`ENOENT`), degrade cleanly without failing.
  - Keep the lock child alive until Chrome has exited and its temp profile is cleaned up, then close stdin / wait for exit.
- **Signal cleanup (User Story 34)**:
  - Install `SIGTERM` and `SIGINT` handlers in both scripts that terminate the Chrome process group, remove the temporary user-data-dir, close the exclusive lock pipe, and exit cleanly without leaving Chrome orphaned under PID 1.
- **Bounded self-tests (Test Seam 5, R8)**:
  - Update `capture.mjs --self-test` (which previously ran `Promise.all(dirs.map(captureWeb))` concurrently) so that self-test runs never spawn more than 1 Chrome at a time even if `horch` is absent, and verify lock acquisition ordering (timeout starts after `ACQUIRED`) and `SIGTERM` cleanup using a fake `horch` stub in both `capture.mjs --self-test` and `text_audit.mjs --self-test`.
- **Zero comments**: Follow ADR 0004 (no comments in `.mjs` code). Keep total product code changes under ~400 lines.

## Test seam

Uses Test Seam 5 (`capture.mjs --self-test` and `text_audit.mjs --self-test` run sequentially, each using a fake `horch` stub for lock-order/signal checks and at most 1 Chrome at a time).

## Steps

1. Add failing self-test checks in `skills/video-capture/scripts/capture.mjs` and `skills/video-qa/scripts/text_audit.mjs` verifying that `horch browser run-exclusive --hold` is invoked before Chrome startup timeouts begin and that `SIGTERM` cleans up the child Chrome and closes the lock pipe.
2. Implement `horch browser run-exclusive --hold` acquisition, post-`ACQUIRED` timeout start, and `SIGTERM`/`SIGINT` cleanup in `skills/video-capture/scripts/capture.mjs` and `skills/video-qa/scripts/text_audit.mjs`, and serialize `capture.mjs --self-test` web checks so it never launches 4 concurrent Chromes.
3. Run the Check command once (sequentially, never two copies at once).

## Out of scope

- `materials.mjs` (Ticket 07), `render_frames.mjs` (Ticket 09), `check_page.py`, `test_starter_page.py`, and video skill docs (Ticket 10), reference snippets (Ticket 15).
- `horch browser` Rust implementation (`crates/horch-core/`, `crates/horch/`, Tickets 01, 03, 06, 11–13).
- `ui-prop-tester` crates (Tickets 02, 04, 05) and T-29 files (`crates/ui-prop-tester/tests/browser_driver.rs`, `crates/ui-prop-tester/tests/support/mod.rs`).
- Teammates and PR 467 files (`crates/horch-core/tests/golden_prompts.rs`, `teammates/_base/fleet-orchestrator.md`, `teammates/_base/fleet-worker.md`, `docs/specs/ticket-format.md`).

## Done when

Both `--self-test` runs pass sequentially with at most 1 active Chrome at any time, proving `ACQUIRED`-before-timeout ordering and `SIGTERM` cleanup.
