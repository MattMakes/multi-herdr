# 19: Build the Explore view and the CSV export

<!-- horch-ticket: 1 -->
**Persona:** primary `frontend-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Check:** `node --test crates/horch/ui-tests/syntax.test.mjs crates/horch/ui-tests/explore.test.mjs && cargo test -p horch --locked -- ui_assets`
**Skills:** `ui-taste`, `tdd`
**Own:** `crates/horch/ui/views/explore.js`, `crates/horch/ui-tests/explore.test.mjs`

Reference: `ai_docs/designs/telemetry-ui/mock-d.html` (functions `explore`,
`pivot`, `pivotTable`, `pivotOutput`, `exportPivot`).
Spec: `docs/specs/telemetry-ui.md` (section 7.3 View 5, 5.2 keys, 6.3
`/api/series`, `/api/breakdown`, `/api/invocations`).

## Goal

Explore answers an ad-hoc question with a pivot in 4 plot modes, a shareable
URL and a CSV file.

## Steps

1. Follow the view contract in `crates/horch/ui/app.js` (ticket 14): `render`
   returns a string and reads no DOM. No inline style, no comment, `esc` on
   each value.
2. Offer only the dimensions that are valid for the metric. When the metric
   changes, replace an invalid dimension with a valid one.
3. Choose the route: `/api/series` or the `series` mode for a time bucket, the
   2-key breakdown for 2 dimensions. `Time bucket: All` uses the 1-key
   breakdown.
4. Build the table with a total column, the stacked bars, the lines and the
   heat map. Each mark cross-filters.
5. Write RFC 4180 CSV: quotes, commas and newlines in a cell.
6. Keep the pivot in the URL through `state.js`.

## Done when

The Check passes for each metric and route pair, the dimension reset, the CSV
rules and an empty result. A live check on a seeded state directory downloads a
file whose rows equal the table. Without a browser, say so in the summary.
