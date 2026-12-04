# 02: Port the chart, table and format modules from the mockup

<!-- horch-ticket: 1 -->
**Persona:** primary `frontend-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `node --test crates/horch/ui-tests/syntax.test.mjs crates/horch/ui-tests/charts.test.mjs`
**Skills:** `tdd`, `design-system`
**Own:** `crates/horch/ui/charts.js`, `crates/horch/ui/tables.js`, `crates/horch/ui/format.js`, `crates/horch/ui-tests/syntax.test.mjs`, `crates/horch/ui-tests/charts.test.mjs`

Reference: `ai_docs/designs/telemetry-ui/mock-d.html` (lines 237 to 600 and 634
to 671 for the primitives, plus `burnChart`, `flowChart`, `invocationHeat`,
`spendCalendar`, `timeline`, `teammateTrendCard`).
Spec: `docs/specs/telemetry-ui.md` (sections 5.3, 6.2 CSP, 7.1, 7.2 items 5 and
6, and the chart of each view in 7.3 and 7.4).

## Goal

3 ES modules hold every chart, table and formatter that the views need. Each
function is pure: plain data in, an HTML or SVG string out. Node can test them
with no browser.

## Steps

1. Write `ui-tests/syntax.test.mjs` first. For each `.js` file under
   `crates/horch/ui/` it must:
   - parse the file with `node --input-type=module --check` and the file on
     stdin. Do not use `node --check <file>`: without a `package.json` it
     accepts a broken ES module;
   - fail on a `style=` attribute, a `<style` element, an inline `on*=`
     handler, `eval`, `new Function` or a comment. The CSP of section 6.2 has
     no `'unsafe-inline'`, so the browser drops inline styles. The mockup uses
     them for swatches and bars: replace each one with a class (`c0` to `c20`),
     an SVG presentation attribute, or a `data-` value that the shell applies
     through the CSSOM.
2. `format.js`: `esc`, money with the `*` unpriced suffix, tokens, percent,
   duration, UTC dates and clocks, project base names with disambiguation, and
   the deterministic teammate color class of section 7.1.
3. `charts.js`: stream graph, stacked bars, lines with guides and end labels,
   circular gauge, sparkline, heat map, 35-day calendar, Sankey flow, burn-down
   (actual, ideal, forecast, manual step, reset guide), session timeline, brush
   contour, legend. Inputs are the response shapes of section 6.3.
4. `tables.js`: sortable header, in-cell proportional bars, row attributes,
   `data-live` cells, empty state.
5. Escape every value that comes from data. Every mark that filters or opens a
   drawer carries `data-*` attributes, `tabindex="0"`, `data-tip` and
   `aria-label`, as the mockup does.
6. Handle an empty series, 1 point, all zeros, 1 bucket, and 21 or more groups.
   No output may hold `NaN`, `Infinity` or `undefined`.

## Done when

The Check passes. It covers each chart with normal, empty and 1-point input,
and 1 case with `<script>` in a label that comes out escaped.
