# 17: Build the Teammates view and the Teammate drawer

<!-- horch-ticket: 1 -->
**Persona:** primary `frontend-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Check:** `node --test crates/horch/ui-tests/syntax.test.mjs crates/horch/ui-tests/teammates.test.mjs && cargo test -p horch --locked -- ui_assets`
**Skills:** `ui-taste`, `tdd`
**Own:** `crates/horch/ui/views/teammates.js`, `crates/horch/ui/drawers/teammate.js`, `crates/horch/ui-tests/teammates.test.mjs`

Reference: `ai_docs/designs/telemetry-ui/mock-d.html` (functions
`teammatesView`, `teammateStats`, `flowChart`, `invocationHeat`,
`teammateTrendCard`, `showTeammate`).
Spec: `docs/specs/telemetry-ui.md` (section 7.3 View 3, 7.4 Fly-out B, 6.3
`/api/invocations` and `/api/breakdown`, 8.1 rollup rows).

## Goal

Teammates shows who is invoked, what happens to each spawn, and what each
teammate costs.

## Steps

1. Follow the view and drawer contract in `crates/horch/ui/app.js` (ticket 14):
   `render` returns a string and reads no DOM. No inline style, no comment,
   `esc` on each value.
2. Build the invocations chart, the leaderboard that joins the 2 routes, the
   trends, the Sankey flow and the rhythm heat map. A teammate that is in only
   1 of the 2 routes still gets a row.
3. Show the `complete_since` note when it is later than `from`.
4. Build the drawer with its 6 tiles, trend, outcomes, models, flow, last 20
   invocations and the filter button. A row with a `record_id` opens the
   Session drawer through `ctx.openSession(id, back)`.

## Done when

The Check passes with fixtures for: refused and failed attempts with a null
`ran_as`, a teammate with invocations and no cost, no invocations, backfilled
rows. A live check on a seeded state directory shows the same totals as the
API. Without a browser, say so in the summary.
