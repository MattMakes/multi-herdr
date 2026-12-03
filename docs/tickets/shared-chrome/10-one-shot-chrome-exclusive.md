# 10: Wrap one-shot Chrome commands in `check_page.py`, `test_starter_page.py`, and video skills

<!-- horch-ticket: 1 -->
**Persona:** primary `backend-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** none
**Check:** `python3 -m unittest skills/one-page-design/scripts/tests/test_starter_page.py`
**Skills:** `tdd`
**Own:** `skills/one-page-design/scripts/check_page.py`, `skills/one-page-design/scripts/tests/test_starter_page.py`, `skills/video-direction/SKILL.md`, `skills/video-motion-match/SKILL.md`
**Do not touch:** `skills/video-capture/`, `skills/video-render/`, `skills/video-qa/`, `skills/ui-redesign/`, `skills/landing-page/`, `crates/`, `teammates/`, `docs/specs/ticket-format.md`

Spec: `docs/specs/shared-chrome.md` (D8 L10 `check_page.py`, L11 `test_starter_page.py`, L12 `video-direction` and `video-motion-match`; User Story 35; Test Seam 5).

## Goal

Ensure one-shot headless Chrome screenshot and PDF commands in `check_page.py`, `test_starter_page.py`, `skills/video-direction/SKILL.md`, and `skills/video-motion-match/SKILL.md` share the machine-wide limit of 1 dedicated Chrome via `horch browser run-exclusive --` whenever `horch` is on `PATH`.

## Requirements

- **L10 (`skills/one-page-design/scripts/check_page.py`)**:
  - When `horch` is found via `shutil.which("horch")`, wrap headless Chrome `--screenshot` / `--print-to-pdf` subprocess invocations with `["horch", "browser", "run-exclusive", "--", ...]` (falling back to direct invocation when `horch` is absent).
  - Adjust the subprocess wait bound so waiting behind `exclusive.lock` for another preview does not cause spurious timeout failures.
- **L11 (`skills/one-page-design/scripts/tests/test_starter_page.py`)**:
  - Wrap Chrome probe/test invocations with `horch browser run-exclusive --` when `horch` is on `PATH`.
  - Add unit tests using a stubbed `horch` on `PATH` (0 real Chromes) verifying `check_page.py` prepends `horch browser run-exclusive --` when `horch` exists and falls back to direct Chrome invocation when `horch` is absent.
- **L12 (`skills/video-direction/SKILL.md` and `skills/video-motion-match/SKILL.md`)**:
  - Update the documented one-shot headless Chrome `--screenshot` commands to wrap with `horch browser run-exclusive --` when `horch` is on `PATH` (retaining `--disable-features=MacAppCodeSignClone` and existing rendering flags).
- **Zero comments**: Follow ADR 0004 (no comments in Python code). Keep changes under ~400 lines.

## Test seam

Uses Test Seam 5 (`python3 -m unittest skills/one-page-design/scripts/tests/test_starter_page.py` with fake `horch` PATH stubs and at most 1 real Chrome).

## Steps

1. Write failing unit tests first in `skills/one-page-design/scripts/tests/test_starter_page.py` verifying that `check_page.py` wraps Chrome with `horch browser run-exclusive --` when `horch` is on `PATH` and invokes Chrome directly when `horch` is absent.
2. Update `skills/one-page-design/scripts/check_page.py` and `skills/one-page-design/scripts/tests/test_starter_page.py` to wrap one-shot Chrome invocations and adjust wait bounds cleanly.
3. Update the one-shot Chrome `--screenshot` commands in `skills/video-direction/SKILL.md` and `skills/video-motion-match/SKILL.md`.
4. Run the Check command once.

## Out of scope

- `materials.mjs` (Ticket 07), `capture.mjs` and `text_audit.mjs` (Ticket 08), `render_frames.mjs` (Ticket 09), UI redesign / landing-page reference snippets (Ticket 15).
- `horch browser` Rust implementation (`crates/horch-core/`, `crates/horch/`, Tickets 01, 03, 06, 11–13).
- `ui-prop-tester` crates (Tickets 02, 04, 05) and T-29 files (`crates/ui-prop-tester/tests/browser_driver.rs`, `crates/ui-prop-tester/tests/support/mod.rs`).
- Teammates and PR 467 files (`crates/horch-core/tests/golden_prompts.rs`, `teammates/_base/fleet-orchestrator.md`, `teammates/_base/fleet-worker.md`, `docs/specs/ticket-format.md`).

## Done when

`python3 -m unittest skills/one-page-design/scripts/tests/test_starter_page.py` passes using at most 1 Chrome instance, and both video skill docs wrap one-shot Chrome commands with `horch browser run-exclusive --`.
