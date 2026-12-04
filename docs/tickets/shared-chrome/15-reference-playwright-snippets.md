# 15: Update UI redesign and landing-page reference snippets to use shared Chrome

<!-- horch-ticket: 1 -->
**Persona:** primary `sonnet-feature`, fallback `opus` · **Parallel:** yes
**Kind:** docs
**Review:** none
**Check:** `cargo test -p horch-core --test skills_catalog`
**Own:** `skills/ui-redesign/references/evidence.md`, `skills/landing-page/references/review-loop.md`
**Do not touch:** `skills/video-capture/`, `skills/video-render/`, `skills/video-qa/`, `skills/video-direction/`, `skills/video-motion-match/`, `skills/one-page-design/`, `crates/`, `teammates/`, `docs/specs/ticket-format.md`

Spec: `docs/specs/shared-chrome.md` (D8 L13 UI redesign and landing-page review reference snippets, User Story 36; Test Seam 3).

## Goal

Update the ad-hoc Playwright reference snippets in `skills/ui-redesign/references/evidence.md` and `skills/landing-page/references/review-loop.md` so workers connect to `horch browser endpoint` with an isolated context (`browser.newContext()`) instead of calling `chromium.launch()` unconditionally.

## Requirements

- **`skills/ui-redesign/references/evidence.md`**:
  - Update the Playwright capture example so that when `horch` is available it obtains the WebSocket endpoint from `horch browser endpoint`, connects via `chromium.connectOverCDP(wsUrl)`, creates an isolated `browser.newContext({ viewport, reducedMotion })` per view (or per run), and closes only the context (`await context.close()`) without calling `browser.close()` on the shared Chrome (falling back to `chromium.launch()` + `browser.close()` only when `horch` is absent).
- **`skills/landing-page/references/review-loop.md`**:
  - Update section 2 ("Capture screenshots") so workers using a local Playwright script connect to `horch browser endpoint` via `chromium.connectOverCDP` with an isolated context and never close the shared browser, matching `evidence.md`.
- **Skill catalog integrity**: Keep skill frontmatter and directory structure valid so `skills_catalog` passes cleanly.

## Test seam

Uses Test Seam 3 (`crates/horch-core/tests/skills_catalog.rs` verifying embedded skill files remain valid with 0 real Chrome processes).

## Steps

1. Review the existing capture sections in `skills/ui-redesign/references/evidence.md` and `skills/landing-page/references/review-loop.md`, verifying current lines and `cargo test -p horch-core --test skills_catalog`.
2. Update `skills/ui-redesign/references/evidence.md` to connect to `horch browser endpoint` via `chromium.connectOverCDP` with `browser.newContext()` and context-only teardown (with fallback when `horch` is unavailable).
3. Update `skills/landing-page/references/review-loop.md` section 2 with the same shared-Chrome Playwright guidance.
4. Run the Check command once.

## Out of scope

- Skill scripts (`materials.mjs`, `capture.mjs`, `text_audit.mjs`, `render_frames.mjs`, `check_page.py`, `test_starter_page.py`, `video-direction/SKILL.md`, `video-motion-match/SKILL.md` — Tickets 07–10).
- `horch browser` Rust implementation and teammate MCP entries (Tickets 01, 03, 06, 11–14).
- `CHANGELOG.md` and `docs/architecture.md` (Ticket 16).
- `ui-prop-tester` crates (Tickets 02, 04, 05) and T-29 files (`crates/ui-prop-tester/tests/browser_driver.rs`, `crates/ui-prop-tester/tests/support/mod.rs`).
- PR 467 files (`crates/horch-core/tests/golden_prompts.rs`, `teammates/_base/fleet-orchestrator.md`, `teammates/_base/fleet-worker.md`, `docs/specs/ticket-format.md`).

## Done when

Both reference files document shared-Chrome attachment via `horch browser endpoint` + `chromium.connectOverCDP` + isolated `browser.newContext()` without closing the shared browser, and the Check passes.
