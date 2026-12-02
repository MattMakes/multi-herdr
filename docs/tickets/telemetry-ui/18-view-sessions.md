# 18: Build the Sessions view and the Session drawer

<!-- horch-ticket: 1 -->
**Persona:** primary `frontend-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Check:** `node --test crates/horch/ui-tests/syntax.test.mjs crates/horch/ui-tests/sessions.test.mjs && cargo test -p horch --locked -- ui_assets`
**Skills:** `ui-taste`, `tdd`
**Own:** `crates/horch/ui/views/sessions.js`, `crates/horch/ui/drawers/session.js`, `crates/horch/ui-tests/sessions.test.mjs`

Reference: `ai_docs/designs/telemetry-ui/mock-d.html` (functions
`sessionsView`, `timeline`, `timelineLane`, `showSession`, `sessionTurns`,
`drawerIdentity`).
Spec: `docs/specs/telemetry-ui.md` (section 7.3 View 4, 7.4 Fly-out A, 6.3
`/api/sessions` and `/api/session/<id>`, 8.1 live rows).

## Goal

Sessions shows what each pane did on a day and across all records, and the
drawer shows each turn of 1 session.

## Steps

1. Follow the view and drawer contract in `crates/horch/ui/app.js` (ticket 14):
   `render` returns a string and reads no DOM. No inline style, no comment,
   `esc` on each value.
2. Build the day timeline, the live table (`live.js`), and the record table
   with server-side search, sort and paging. Debounce the search, drop a stale
   response, and keep the focus in the search box.
3. Build the drawer: identity grid, invocation record or its note, tokens per
   turn, cumulative cost, context size with the threshold line and compaction
   markers, and the back button.
4. `reasoning` is part of `output`: show it in the tooltip and do not add it.
   A subagent turn has no point on the context curve.

## Done when

The Check passes with fixtures for: 0 rows, 412 rows with paging, a session
that crosses midnight, null context, subagent and unpriced turns, a null
invocation. A live check on a seeded state directory opens both drawers and
goes back. Without a browser, say so in the summary.
