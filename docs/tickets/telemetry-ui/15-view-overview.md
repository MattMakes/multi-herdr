# 15: Build the Overview view

<!-- horch-ticket: 1 -->
**Persona:** primary `frontend-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Check:** `node --test crates/horch/ui-tests/syntax.test.mjs crates/horch/ui-tests/overview.test.mjs && cargo test -p horch --locked -- ui_assets`
**Skills:** `ui-taste`, `tdd`
**Own:** `crates/horch/ui/views/overview.js`, `crates/horch/ui-tests/overview.test.mjs`

Reference: `ai_docs/designs/telemetry-ui/mock-d.html` (functions `overview`,
`overviewPool`, `insights`, `spendCalendar`, `noticesTable`).
Spec: `docs/specs/telemetry-ui.md` (section 7.3 View 1, section 8.1 rows that
name Overview, section 7.2 items 4 to 6).

## Goal

Overview answers what the fleet does and what it costs now, from live data.

## Steps

1. Follow the view contract in `crates/horch/ui/app.js` (ticket 14): `render`
   returns a string and reads no DOM. Use `charts.js`, `tables.js`, `format.js`
   and `live.js`. No inline style, no comment, `esc` on each value.
2. Build the spend stream with the 11 `Stack by` keys, the pools rail, the 6
   insight tiles with their definitions (`docs/specs/telemetry.md` section
   9.1), the top-plan chip, the live panes, the 35-day calendar and the
   notices.
3. Show a pool with no window, an unknown pool, a manual pool and a scoped
   window as section 8.1 states.
4. Each mark cross-filters. Each cost with unpriced events shows `*`.

## Done when

The Check passes with fixtures for: normal data, no data, unpriced events, 1
overridden pool, 1 keyless pool, an idle substituted pane. In a live check on a
seeded state directory (`ui-tests/seed.mjs`), an SSE update changes the live
numbers and keeps the scroll position and the sort. Without a browser, say so in the
summary.
