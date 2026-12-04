# 23: Run the browser pass over the live UI

<!-- horch-ticket: 1 -->
**Persona:** primary `qa-engineer`, fallback `opus` · **Parallel:** yes
**Kind:** report
**Check:** none
**Own:** `ai_docs/designs/telemetry-ui/browser-pass.md`

Reference: `ai_docs/designs/telemetry-ui/mock-d.html`.
Spec: `docs/specs/telemetry-ui.md` (sections 7, 8.1, 9.2 item 6).

## Goal

1 report says which parts of the UI work in a real browser and which do not,
with each section 8.1 row checked.

## Steps

1. This ticket needs a real browser. If your sandbox cannot open one, send
   BLOCKED: at once.
2. Build horch. Seed a scratch state directory with
   `node crates/horch/ui-tests/seed.mjs <dir>`. Run the collector with
   `HORCH_STATE_DIR=<dir>`, `HORCH_LEDGER_DB` on a scratch file and
   `HORCH_TELEMETRY_PORT=0`. Never use the operator's state directory. Stop the
   collector by its pid at the end.
3. Check all 6 views, both drawers, the Set usage modal, filters, chips, brush,
   URL reload, theme, each keyboard shortcut, CSV export and refresh.
4. Check the SSE rules: no scroll jump, no lost focus, no lost form input, and
   a reconnect after the collector restarts.
5. Read the console: 0 errors and 0 CSP violations.
6. Check each row of section 8.1 and mark it pass or fail.
7. Write the report: 1 finding per line with an id (B1, B2), severity, view,
   steps, actual, expected, file. `ai_docs/` is in `.gitignore`, so commit it
   with `git add -f`.

## Done when

The report is committed. It has a result for each section 8.1 row and for each
check in steps 3 to 5.
