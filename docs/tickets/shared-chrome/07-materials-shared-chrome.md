# 07: Attach `materials.mjs` to shared Chrome with isolated context and exclusive fallback

<!-- horch-ticket: 1 -->
**Persona:** primary `backend-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** none
**Check:** `node skills/video-capture/scripts/materials.mjs --self-test`
**Skills:** `tdd`
**Own:** `skills/video-capture/scripts/materials.mjs`
**Do not touch:** `skills/video-capture/scripts/capture.mjs`, `skills/video-render/scripts/render_frames.mjs`, `skills/video-qa/scripts/text_audit.mjs`, `skills/one-page-design/`, `crates/`, `teammates/`, `docs/specs/ticket-format.md`

Spec: `docs/specs/shared-chrome.md` (D4, D8 L7 `materials.mjs`, User Story 31; Test Seam 5).

## Goal

Update `skills/video-capture/scripts/materials.mjs` so it attaches to the machine's shared Chrome via `horch browser endpoint` in an isolated CDP browser context by default (with hidden scrollbars via CDP), falling back to a dedicated Chrome behind `horch browser run-exclusive --hold` only when `CHROME_PATH` is explicitly overridden or `horch` is unavailable.

## Requirements

- **Default shared-Chrome attachment (D4, D8 L7)**:
  - When `CHROME_PATH` is not explicitly set and `horch` is available, run `horch browser endpoint` to obtain the WebSocket debugger URL.
  - Connect to the shared Chrome, call `Target.createBrowserContext({ disposeOnDetach: true })`, create the page target inside that `browserContextId`, attach to the page session, and hide scrollbars per page via CDP `Emulation.setScrollbarsHidden({ hidden: true })` (relying on `--force-color-profile=srgb` already enabled on the shared Chrome).
  - On normal exit and error cleanup, dispose only the created context via `Target.disposeBrowserContext({ browserContextId })` and close the WebSocket; **never** call `Browser.close` in shared mode.
- **Dedicated-Chrome fallback**:
  - When `CHROME_PATH` is explicitly set or `horch` is not installed (`ENOENT`), launch a dedicated Chrome behind `horch browser run-exclusive --hold` (when `horch` is available; waiting for `ACQUIRED` before starting the Chrome startup timeout) and install `SIGTERM`/`SIGINT` cleanup handlers to kill the Chrome process group and close the lock pipe.
- **Self-test coverage (Test Seam 5)**:
  - Update `--self-test` to verify shared-Chrome attachment against a mock/stubbed `horch browser endpoint` + loopback mock CDP server (verifying `Target.createBrowserContext({ disposeOnDetach: true })`, `Emulation.setScrollbarsHidden`, `Target.disposeBrowserContext`, and zero `Browser.close` calls), while retaining the existing `CHROME_PATH` refusal check. Ensure `--self-test` launches at most 1 real Chrome instance.
- **Zero comments**: Follow ADR 0004 (no comments in `.mjs` code). Keep changes under ~400 lines.

## Test seam

Uses Test Seam 5 (`node skills/video-capture/scripts/materials.mjs --self-test` with a fake `horch` stub and loopback mock CDP server, plus <= 1 real Chrome).

## Steps

1. Add failing self-test checks in `skills/video-capture/scripts/materials.mjs` verifying shared-endpoint CDP isolation (`Target.createBrowserContext`, `Emulation.setScrollbarsHidden`, `Target.disposeBrowserContext`, no `Browser.close`) and preserving the `CHROME_PATH` refusal check.
2. Implement shared-Chrome attachment via `horch browser endpoint` and dedicated fallback behind `horch browser run-exclusive --hold` with `SIGTERM`/`SIGINT` cleanup in `skills/video-capture/scripts/materials.mjs`.
3. Run the Check command once (never two copies at once).

## Out of scope

- `capture.mjs` and `text_audit.mjs` (Ticket 08), `render_frames.mjs` (Ticket 09), `check_page.py`, `test_starter_page.py`, and video skill docs (Ticket 10), reference snippets (Ticket 15).
- `horch browser` Rust implementation (`crates/horch-core/`, `crates/horch/`, Tickets 01, 03, 06, 11–13).
- `ui-prop-tester` crates (Tickets 02, 04, 05) and T-29 files (`crates/ui-prop-tester/tests/browser_driver.rs`, `crates/ui-prop-tester/tests/support/mod.rs`).
- Teammates and PR 467 files (`crates/horch-core/tests/golden_prompts.rs`, `teammates/_base/fleet-orchestrator.md`, `teammates/_base/fleet-worker.md`, `docs/specs/ticket-format.md`).

## Done when

`node skills/video-capture/scripts/materials.mjs --self-test` passes using at most 1 Chrome instance, verifying isolated shared-Chrome attachment and the `CHROME_PATH` refusal check.
