# 09: Serialize dedicated Chrome, cap scene workers, and add signal cleanup in `render_frames.mjs`

<!-- horch-ticket: 1 -->
**Persona:** primary `backend-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** none
**Check:** `node skills/video-render/scripts/render_frames.mjs --self-test`
**Skills:** `tdd`
**Own:** `skills/video-render/scripts/render_frames.mjs`
**Do not touch:** `skills/video-capture/`, `skills/video-qa/`, `skills/one-page-design/`, `crates/`, `teammates/`, `docs/specs/ticket-format.md`

Spec: `docs/specs/shared-chrome.md` (D8 L8 `render_frames.mjs`, User Stories 32–34; Test Seam 5; ADR 0194).

## Goal

Update `skills/video-render/scripts/render_frames.mjs` so multi-scene rendering never spawns 8 simultaneous Chromes, every dedicated Chrome runs behind `horch browser run-exclusive --hold` with its startup timeout started only after `ACQUIRED`, and `SIGTERM`/`SIGINT` cleanly stop Chrome and release the lock.

## Requirements

- **Preserve pixel-exact rendering and ADR 0194 foreground-tab contract**:
  - Retain `--disable-gpu`, `--force-device-scale-factor=1`, `--disable-lcd-text`, `--font-render-hinting=none`, `--hide-scrollbars`, `--allow-file-access-from-files`, `--disable-features=MacAppCodeSignClone`, and foreground-tab capture (do not switch to `Target.createTarget`, per ADR 0194).
- **Exclusive lock and bounded multi-scene Chrome concurrency**:
  - Acquire `horch browser run-exclusive --hold` and wait for `ACQUIRED\n` **before** launching Chrome and **before** starting the Chrome startup timeout (degrading cleanly if `horch` is absent with `ENOENT`).
  - Change multi-scene default worker concurrency so `render_frames.mjs` never spawns 8 simultaneous Chrome instances (serializing Chrome ownership through the exclusive lock and capping default Chrome-owning scene concurrency to 1).
- **Signal cleanup (User Story 34)**:
  - Install `SIGTERM` and `SIGINT` handlers that stop the spawned Chrome process group, clean up its temporary user-data-dir, close the exclusive lock pipe, and exit cleanly without leaving Chrome orphaned under PID 1.
- **Self-test coverage (Test Seam 5)**:
  - Extend `--self-test` with checks using a fake `horch` stub verifying `horch browser run-exclusive --hold` is acquired before the Chrome startup timeout starts, multi-scene mode does not spawn parallel Chromes, and `SIGTERM` cleans up Chrome and releases the lock. Ensure `--self-test` launches at most 1 Chrome at a time.
- **Zero comments**: Follow ADR 0004 (no comments in `.mjs` code). Keep changes under ~400 lines.

## Test seam

Uses Test Seam 5 (`node skills/video-render/scripts/render_frames.mjs --self-test` with a fake `horch` stub and at most 1 Chrome at a time).

## Steps

1. Add failing self-test checks in `skills/video-render/scripts/render_frames.mjs` verifying `horch browser run-exclusive --hold` ordering before startup timeout, serialized multi-scene Chrome ownership, and `SIGTERM` cleanup.
2. Implement `horch browser run-exclusive --hold` acquisition, serialized Chrome-owning multi-scene concurrency, and `SIGTERM`/`SIGINT` cleanup in `skills/video-render/scripts/render_frames.mjs`.
3. Run the Check command once (never two copies at once).

## Out of scope

- `materials.mjs` (Ticket 07), `capture.mjs` and `text_audit.mjs` (Ticket 08), `check_page.py`, `test_starter_page.py`, and video skill docs (Ticket 10), reference snippets (Ticket 15).
- `horch browser` Rust implementation (`crates/horch-core/`, `crates/horch/`, Tickets 01, 03, 06, 11–13).
- `ui-prop-tester` crates (Tickets 02, 04, 05) and T-29 files (`crates/ui-prop-tester/tests/browser_driver.rs`, `crates/ui-prop-tester/tests/support/mod.rs`).
- Teammates and PR 467 files (`crates/horch-core/tests/golden_prompts.rs`, `teammates/_base/fleet-orchestrator.md`, `teammates/_base/fleet-worker.md`, `docs/specs/ticket-format.md`).

## Done when

`node skills/video-render/scripts/render_frames.mjs --self-test` passes with at most 1 active Chrome at any time, proving exclusive-lock acquisition, bounded multi-scene Chrome concurrency, and `SIGTERM` cleanup.
