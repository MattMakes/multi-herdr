# 25: Fix the browser and design findings

<!-- horch-ticket: 1 -->
**Persona:** primary `frontend-developer`, fallback `opus` · **Parallel:** yes
**Kind:** quality
**Review:** light
**Check:** `node --test "crates/horch/ui-tests/*.test.mjs" && cargo test -p horch --locked -- ui_assets`
**Skills:** `ui-taste`, `design-system`, `debug`
**Own:** `crates/horch/ui/`, `crates/horch/ui-tests/`, `ai_docs/designs/telemetry-ui/browser-pass.md`, `ai_docs/designs/telemetry-ui/critique.md`

Reference: `ai_docs/designs/telemetry-ui/mock-d.html`.
Inputs: `ai_docs/designs/telemetry-ui/browser-pass.md` (ticket 23) and
`ai_docs/designs/telemetry-ui/critique.md` (ticket 24).
Spec: `docs/specs/telemetry-ui.md` (sections 7 and 8.1).

## Goal

Every failed section 8.1 row and every blocking or high-cost finding is fixed.

## Steps

1. Fix each failed parity row first, then each blocking finding, then each
   other high-cost finding. For a behavior defect, write the Node test first.
2. Add 1 result line to each finding in the 2 reports: fixed, or not fixed with
   a reason. Commit them with `git add -f`.
3. A finding in the Rust server is outside your Own paths. Send QUESTION: with
   the finding id, and recommend a fix task for `rust-developer` that blocks
   ticket 26.
4. Look at each fix in a browser on a seeded scratch state directory, at the
   width and theme of the finding. Without a browser, say so in the summary.

## Done when

The Check passes, each finding has a result line, and no section 8.1 row fails.
