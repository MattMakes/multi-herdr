# 24: Critique the visual design at 3 widths and 2 themes

<!-- horch-ticket: 1 -->
**Persona:** primary `design-critic`, fallback `opus` · **Parallel:** yes
**Kind:** report
**Check:** none
**Own:** `ai_docs/designs/telemetry-ui/critique.md`

Reference and direction contract: `ai_docs/designs/telemetry-ui/mock-d.html`.
Spec: `docs/specs/telemetry-ui.md` (sections 7.1 to 7.4, 9.2 item 6).

## Goal

1 scored critique compares the live UI with mockup D and ranks what must be
fixed before the TUI goes away.

## Steps

1. This ticket needs a real browser. If your sandbox cannot open one, send
   BLOCKED: at once.
2. Build horch. Seed a scratch state directory with
   `node crates/horch/ui-tests/seed.mjs <dir>`. Run the collector with
   `HORCH_STATE_DIR=<dir>`, `HORCH_LEDGER_DB` on a scratch file and
   `HORCH_TELEMETRY_PORT=0`. Never use the operator's state directory. Stop the
   collector by its pid at the end.
3. Look at each view, both drawers and the Set usage modal at 390, 768 and
   1440 px, in the dark and the light theme.
4. Check overflow, WCAG AA contrast, 44 px targets, focus, reduced motion, and
   the empty, loading and error states.
5. Write findings with an id (C1, C2), severity, view, width, theme, problem
   and expected change. Make each finding clear without its screenshot. Do not
   commit screenshots. `ai_docs/` is in `.gitignore`, so commit the critique
   with `git add -f`.

## Done when

The critique is committed, with the scores, the ranked findings and a clear
statement of which findings block the TUI removal.
