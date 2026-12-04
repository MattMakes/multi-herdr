# 16: Build the Pools view and the Set usage modal

<!-- horch-ticket: 1 -->
**Persona:** primary `frontend-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Check:** `node --test crates/horch/ui-tests/syntax.test.mjs crates/horch/ui-tests/pools.test.mjs && cargo test -p horch --locked -- ui_assets`
**Skills:** `ui-taste`, `tdd`
**Own:** `crates/horch/ui/views/pools.js`, `crates/horch/ui-tests/pools.test.mjs`

Reference: `ai_docs/designs/telemetry-ui/mock-d.html` (functions `poolsView`,
`poolPanel`, `poolWindow`, `burnChart`, `showOverride`, `saveOverride`,
`poolHistory`).
Spec: `docs/specs/telemetry-ui.md` (section 7.3 View 2, 6.3
`/api/quota/history` and `POST /api/quota/override`, 8.1 pool rows).

## Goal

Pools shows how close each limit is, and the operator can set, force and clear
an override.

## Steps

1. Follow the view contract in `crates/horch/ui/app.js` (ticket 14): `render`
   returns a string and reads no DOM. No inline style, no comment, `esc` on
   each value.
2. Build 1 card per pool with each unscoped and scoped window, its 4 stats, the
   burn-down chart from real history, the top 5 teammates, and the override
   banner.
3. Build the modal: slider and number stay equal, a window selector for a
   keyless pool, reset time, hold, note with a 240-character limit, inline
   error text from the server, and no loss of input on an error or on an SSE
   frame.
4. `Mark exhausted` posts `force_state` and shows an undo toast. `Clear
   override` posts `clear`. The API has no state-only clear, so undo posts
   `clear` and then posts again each override that the pool had before.
5. Build the override and refusal history table from the 2 routes.

## Done when

The Check passes with fixtures for: a window with 1 history point, a manual
step, a past reset time, a keyless pool, a forced state. It also covers the
request body of each write. In a live check on a seeded state directory, a saved override
appears after the SSE frame and in `horch quota`. Without a browser, say so in
the summary.
