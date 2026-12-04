# 20: Build the System view

<!-- horch-ticket: 1 -->
**Persona:** primary `frontend-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Check:** `node --test crates/horch/ui-tests/syntax.test.mjs crates/horch/ui-tests/system.test.mjs && cargo test -p horch --locked -- ui_assets`
**Skills:** `ui-taste`, `tdd`
**Own:** `crates/horch/ui/views/system.js`, `crates/horch/ui-tests/system.test.mjs`

Reference: `ai_docs/designs/telemetry-ui/mock-d.html` (functions `systemView`,
`systemFiles`).
Spec: `docs/specs/telemetry-ui.md` (section 7.3 View 6, 6.3 `/api/snapshot`
`server` object).

## Goal

System shows the health of the collector, its tick times, its files and its
effective policy.

## Steps

1. Follow the view contract in `crates/horch/ui/app.js` (ticket 14): `render`
   returns a string and reads no DOM. No inline style, no comment, `esc` on
   each value.
2. Build the tick chart with the 9 phases in the tooltip, the stat strip, the
   read-only policy table, the files and coverage table with the
   `Invocations complete since` callout, and the unread table.
3. Show `last_error` when it is present. Show every policy key that the server
   sends, so a new key needs no change here.

## Done when

The Check passes with fixtures for: 0 ticks, 1 tick, 180 ticks, an error, a
missing file, an unknown policy key. A live check on a seeded state directory
updates the tick chart on SSE. Without a browser, say so in the summary.
