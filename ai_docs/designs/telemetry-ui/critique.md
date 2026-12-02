# Design critique: telemetry web UI against mockup D

Target: the built horch telemetry UI (`crates/horch/ui/`), branch
`fleet/telemetry-ui` at `ba418d86`, compared with
`ai_docs/designs/telemetry-ui/mock-d.html`.

Setup: a scratch state directory seeded by `crates/horch/ui-tests/seed.mjs`
(1,153 events, 284 invocations, 284 sessions, 5 pools). The collector ran with
`HORCH_STATE_DIR` on that directory, `HORCH_LEDGER_DB` on a scratch file and
`HORCH_TELEMETRY_PORT=0`. Each page was opened in a tab of the shared
headless Chrome. The mockup was rendered the same way for the comparison.

Design read: an operator dashboard for 1 person who runs an agent fleet. The
tone is quiet and instrument-like, the structure is a masthead, a time brush, a
filter bar and stacked cards, and the density is dense.

## Coverage

| Surface | 390 px | 768 px | 1440 px | Dark | Light |
|---|---|---|---|---|---|
| Overview, Pools, Teammates, Sessions, Explore, System | checked | checked | checked | checked | checked |
| Session drawer, Teammate drawer (with Back) | checked | checked | checked | checked | checked |
| Set usage modal | checked | checked | checked | checked | checked |
| Empty state (`filter=teammate:nobody`), all 6 views | checked | - | checked | checked | checked |
| Loading state (API delayed 5 s) | - | - | checked | checked | - |
| Error state (API 500), view and drawer | - | - | checked | checked | - |
| Collector offline (stream and snapshot aborted) | - | - | checked | checked | - |

Not checked: the 320, 375, 414 and 1280 px widths (the ticket names 390, 768
and 1440). Image `alt` text. SSE in-place updates and keyboard shortcuts (T-23
owns them). Measured: document overflow, scroll containers, contrast of every
visible text node, target sizes, label wraps, focus on 40 tab stops, reduced
motion, and the rendered size of SVG text.

## Score

| Axis | Score | Reason |
|---|---|---|
| Intent | 4 | Each view answers its 1 question. The layout follows mockup D closely. |
| Hierarchy | 3 | Primary and secondary are clear. Overview and System lose their order when the notices tables grow to thousands of pixels. |
| Craft | 3 | Tokens, contrast and focus are right. Chart text scales from 6.5 px to 23 px, the tick chart clips its axis labels, and the masthead wraps. |
| Specificity | 4 | All content is fleet data. Nothing is filler. |
| Restraint | 4 | 1 accent, no ornament. The Pools burn-down draws a dot on every history point. |
| Usability | 2 | The loading state is blank, the error state says the view is not built, and Explore and System are off-screen at 390 px. |

Total: 20 of 30. Verdict: **Needs work**. No critical gate fails. Gates A5,
T3 and S2 fail at major severity, and Usability is 2.

## Hard gates

| Gate | Result | Evidence |
|---|---|---|
| A1 body contrast 4.5:1 | pass | 0 failures in 54 page audits. The only pair under 4.5:1 is the disabled `Clear override` button in light (3.15:1). WCAG exempts disabled controls. |
| A2 focus ring 3:1 | pass | `--accent` 2 px outline on `--bg`, both themes. |
| A3 button text on fill | pass | Accent fills use `--accent-ink`. |
| A4 visible focus | pass | 40 of 40 tab stops show a 2 px accent outline or a 1.5 px ink stroke (stream layers). The ring has no transition. |
| A5 44 px targets | **fail (major)** | See C11. |
| A6 not color alone | pass | Pool states and the live pill carry text. The reconnecting pill changes to a hollow ring. |
| A7 reduced motion | pass | With `reduce`, 0 elements animate. Without it, only `appear 0.28s` runs. |
| T1 at most 3 families | pass | body, mono, heading. See C14 for the fallback. |
| T3 nothing below 12 px | **fail (major)** | HTML text is 12.8 px or more. SVG text renders at 6.5 px. See C4. |
| T4 scale ratio 1.2 | fail (minor) | 12.8, 14.4, 16 px steps have ratios 1.125 and 1.11. The spec sets these tokens. |
| T8 tabular numbers | pass | `font-variant-numeric: tabular-nums` on `body`. |
| C1 to C3, C6 color | pass | 1 accent, under 5 % of each view, no pure black or white, no gradient text. |
| L2 no page overflow | pass | `scrollWidth == innerWidth` on all 54 pages. |
| L3 no wrapped labels | pass | No button, nav or tab label wraps on screen. |
| S2 loading, empty, error | **fail (major)** | Empty passes. Loading and error fail. See C2 and C3. |

## Findings

Ranked by severity, then by how much of the UI they affect. "Mock shares" means
mockup D has the same defect. It is still a finding, because the ticket asks for
the fixes that the TUI removal needs.

### C1. Notices tables grow without a limit. Blocks TUI removal.

- Severity: major. Views: Overview (Collector notices), System (Unread
  sessions). Widths: all. Themes: both.
- Problem: each unread session is 1 row. With the seeded state, the 2 tables
  hold about 280 rows. The Overview page is 10,152 px tall at 1440 px and
  10,981 px at 390 px. The System page is 9,870 px tall. Live panes, the
  calendar and the policy table become hard to reach. Mockup D shows 2 rows.
- Expected: group unread sessions by reason, with 1 row and a count for each
  reason, or show the newest 10 rows and a `Show all <N>` button. Apply the same
  limit on Overview and on System.

### C2. The loading state is a blank page.

- Severity: major. Views: all. Widths: all. Themes: both.
- Problem: while a view loads, `#view` is empty and has `aria-busy="true"`.
  With the API delayed 5 s, the area below the filter bar was empty after 1.5 s,
  and the brush had no contour. The operator cannot tell a slow load from a
  broken page.
- Expected: keep the previous view visible with reduced opacity, or render the
  card frames with a `Loading…` line. Do not clear the content until the new
  data arrives.

### C3. The error state says the view is not built. Blocks TUI removal.

- Severity: major. Views: all 6 views and both drawers. Width: 1440 checked.
  Theme: dark checked.
- Problem: when 1 query returns 500, `paintViewError` (`crates/horch/ui/app.js:257`)
  replaces the whole view with the heading, the line `This view is not built
  yet.` and the error text. The drawer shows `This drawer is not built yet.` The
  copy is false, and 1 failed card hides every other card.
- Expected: keep the view heading and subtitle. Show `Could not load <view>:
  <error>` and a `Retry` button. Remove the "not built" copy from the error
  path.

### C4. Chart text scales with the chart width.

- Severity: major. Views: Overview (stream, calendar), Teammates (bars, Sankey,
  rhythm), System (tick chart), Pools (burn-down), drawers. Widths: all. Themes:
  both. Mock shares.
- Problem: SVG text is set in viewBox units, so its rendered size follows the
  card width. Measured glyph sizes: stream and tick axis about 6.5 px at 390 px;
  Sankey and rhythm about 7.5 px at 390 px; calendar, Sankey and rhythm labels
  about 23 px at 1440 px. Small labels are not legible. Large labels compete
  with the card headings.
- Expected: chart labels at a fixed 12.8 px (`--xs`) at every width. For
  example, size the viewBox from the container width, or set the text size in
  CSS pixels after a resize.

### C5. The tick chart misreports its axis. Blocks TUI removal.

- Severity: major. View: System, Collector tick timing. Widths: all. Themes:
  both.
- Problem: the left axis clips its labels. `5735.8 ms` shows as `735.8 ms`, so
  the reader misreads the scale by 10 times. The first tick (5.7 s at startup)
  sets the scale, so all later ticks (about 10 ms) lie flat on 0. The x axis
  repeats `02:52` 4 times, because ticks are 2 s apart and the labels show only
  minutes. Mockup D clips its labels the same way.
- Expected: size the left gutter to the widest label. Scale the y axis to the
  95th percentile and mark points above it at the top edge with their value.
  Show seconds on the x labels, or use fewer labels.

### C6. Teammate colors change and collide.

- Severity: major. Views: all charts, tables and drawers. Widths: all. Themes:
  both.
- Problem 1: colors change when the first snapshot arrives. Without a
  snapshot, `sonnet` is blue and `codex-sol` is purple in the stream graph.
  After the snapshot, `sonnet` is orange and `codex-sol` is green. Spec 7.1
  requires 1 color for each teammate in all views.
- Problem 2: active teammates get palette slots that look alike. Dark:
  `frontend-developer` (`#78abff`) and `orchestrator` (`#99b8ff`). Light:
  `sonnet` (`#ad492d`) and `codex-terra` (`#a45814`). Their stream layers and
  legend dots cannot be told apart.
- Expected: compute the color from a roster that does not depend on the
  snapshot timing. Order the palette so that consecutive slots differ in hue.

### C7. The manual override step is drawn as the Actual line.

- Severity: major. View: Pools, `codex` 7d window. Widths: all. Themes: both.
- Problem: the override sets 50 % on a probe of 2 %. The chart draws a
  vertical accent segment from 0 % to 50 % at `Now`. It does not draw the green
  `--ok` step from 2 % to 50 % that spec 7.3 requires, so the chart reads as a
  real jump in usage. The `claude` 7d window draws its green step correctly.
- Expected: draw the green step with stroke width 3 from the probe value to the
  override value, with the tooltip `Manual override · 2% -> 50%`. Do not plot a
  0 % point that has no history entry.

### C8. The masthead wraps and shifts at 1440 px.

- Severity: major. View: all (masthead). Width: 1440 (also 768). Themes: both.
- Problem: mockup D puts the brand, nav and connection group on 1 row. In the
  live UI, the connection group (URL, status, Refresh, theme, `?`) wraps to a
  second row under the brand, and the header is 40 px taller. Before the first
  snapshot, the summary reads `Waiting for the collector` and the header fits on
  1 row. When the snapshot arrives, the header grows to 2 rows and the page
  moves down.
- Expected: 1 row at 1280 px and wider, as in the mock. Keep the summary on its
  own line under the brand name with `white-space: nowrap`. Shorten the URL to
  `:<port>` with the full URL in a tooltip if space is short.

### C9. The nav hides 2 views at 390 px.

- Severity: major. View: all (nav). Width: 390. Themes: both. Mock shares.
- Problem: the nav row is 547 px wide in 358 px and scrolls horizontally.
  Explore and System are off-screen, and nothing shows that the row scrolls.
- Expected: at 540 px and below, wrap the nav pills onto 2 rows, or use 3
  columns of pills.

### C10. Session records hides Cost and State at 1440 px.

- Severity: major. View: Sessions, Session records. Widths: 1440 and below.
  Themes: both. Mock shares.
- Problem: the table is wider than its card at 1440 px. Output, Cost, Minutes
  and State are off-screen. The horizontal scrollbar is at the bottom of a
  200-row table, and macOS hides it until scroll. The Role column is about
  290 px wide for names of about 15 characters.
- Expected: limit the Role column width. Show Cost and State before the token
  columns, or keep the first column sticky and show an edge shadow when the
  table scrolls.

### C11. Many targets are 32 px tall at 768 and 1440 px.

- Severity: minor. Views: all. Widths: 768, 1440. Themes: both. Mock shares.
- Problem: sort header buttons, legend pills, `.text-button` links and the
  `Top plan` chip have `min-height: 32px`. The 44 px rule applies only at
  540 px and below. A 768 px screen is often a touch tablet. The `?` button is
  34 px wide. Bars in the Teammate drawer trend chart are 12 to 14 px wide and
  are focusable click targets.
- Expected: raise these targets to 44 px also under `(pointer: coarse)`, or add
  a 44 px hit area with padding or `::after`. Make `?` square at 44 px.

### C12. The Context size card contradicts its chart.

- Severity: minor. View: Session drawer. Widths: all. Themes: both.
- Problem: the card header says `Context unreadable` while the chart plots 3
  context points.
- Expected: show `<current> / <threshold> tokens` when context points exist.
  Show `Context unreadable` only when there is no point to plot.

### C13. The google pool subtitle prints an epoch date.

- Severity: minor. View: Overview, Usage pools rail. Widths: all. Themes: both.
- Problem: the subtitle reads `5h:gpt-oss 0%, resets 1970-01-01T00:00:00Z · 7d
  gemini 10%`. The seed state has an epoch `resets_at` on 6 google windows, and
  the UI prints the raw note.
- Expected: format scoped windows as for `claude` (`7d fable 98%`). Treat an
  epoch reset time as unknown and do not print it.

### C14. The mono and heading tokens fall back to defaults in Chrome.

- Severity: minor. Views: all. Widths: all. Themes: both. Mock shares.
- Problem: `ui-monospace` and `ui-rounded` work only in Safari. Chrome renders
  `--mono` as Courier and `--heading` as the system font. The masthead summary,
  chart axes, badges and the Sankey look thin and dated in Chrome.
- Expected: `--mono: ui-monospace, SFMono-Regular, Menlo, Consolas,
  monospace`. `--heading: ui-rounded, "SF Pro Rounded", system-ui, sans-serif`.
  This changes a spec token, so the spec owner must agree.

### C15. The range label is missing on 4 views.

- Severity: minor. Views: Overview, Pools, Explore, System. Widths: all. Themes:
  both.
- Problem: mockup D shows the range (`Nov 2 — Dec 1 · UTC`) at the right of
  every view heading. The live UI shows it only on Teammates and Sessions. On
  Overview, the `Top plan` chip uses that place.
- Expected: show the range label on every view. Put the `Top plan` chip next to
  it.

### C16. Empty and short charts leave large empty boxes.

- Severity: minor. View: Overview, Spend over time. Widths: 1440, 768. Themes:
  both.
- Problem: with no data, the card keeps a height of about 370 px under the line
  `No records in this selection.` With data, the stream card has about 120 px
  of empty space under the legend, because the pools rail is taller.
- Expected: fit the card height to its content. Give the empty message a
  minimum height of about 160 px and center it.

### C17. Session records shows 2 empty messages.

- Severity: minor. View: Sessions, empty selection. Widths: all. Themes: both.
- Problem: the card shows `No sessions match this selection.` and then `No
  matching sessions`.
- Expected: 1 message.

### C18. Explore misaligns numeric headers.

- Severity: minor. View: Explore, Results table. Widths: all. Themes: both. Mock
  shares the alignment defect.
- Problem: numeric column headers are left-aligned and their values are
  right-aligned, so a header can sit 200 px from its numbers at 1440 px. The
  `Export CSV` button uses the accent fill, and in mockup D it uses the outline
  style.
- Expected: right-align the headers of numeric columns. Use the outline style
  for `Export CSV`, as in the mock.

### C19. Row heights vary in the Last 20 invocations table.

- Severity: minor. View: Teammate drawer. Widths: all. Themes: both.
- Problem: rows with a `Ran as` button are 49 px tall. Rows with `—` are 38 px
  tall.
- Expected: 1 row height for all rows.

### C20. The Leaderboard has fewer in-cell bars than the mock.

- Severity: minor. View: Teammates, Leaderboard. Widths: all. Themes: both.
- Problem: mockup D draws a proportional bar under every numeric column. The
  live table draws bars only under Invocations, Tokens and Cost.
- Expected: add bars to the other numeric columns, or record the reduction as a
  decision.

### C21. The burn-down draws a dot on every history point.

- Severity: minor. View: Pools, `claude` 7d window. Widths: all. Themes: both.
- Problem: the Actual line draws about 35 dots, 1 for each quota history
  entry. The dots hide the slope.
- Expected: draw the Actual line without dots, and mark only `Now` and the
  window start.

## Results of the fix ticket (T-25)

Checked in the shared Chrome on a seeded scratch state at 390, 768, 1280 and 1440 px in both themes, with 0 CSP violations. Each result has a node test where a test can cover it.

- C1: fixed. Overview groups unread sessions by reason and shows at most 10 notice rows. System shows 20 unread rows and `Show all N`. Overview is 2,324 px tall at 1280 with the seed.
- C2: fixed. A first load and a view change show the heading and `Loading <view>…`. A reload of the same view keeps the old content at reduced opacity.
- C3: fixed. A failed load keeps the heading and intro, shows `Could not load <view>: <error>` and a `Retry` button. A failed drawer shows the same with its own `Retry`. No "not built" copy is left.
- C4: fixed. Chart text renders at 12.8 px at every width (a `--text-scale` per chart from its viewBox and its shown width). A chart in a scroll box keeps a minimum width so the scale stays at most 1.5. Crowded axis labels are hidden. Bars, burn-down and calendar have gutters for the largest label. If a label still cannot fit, only that chart's text shrinks. Measured: 0 clipped labels and a 15 px line box (12.8 px text) on all charts at 390, 768, 1280 and 1440 px.
- C5: fixed. The left gutter fits the widest axis label. The y axis scales to the 95th percentile x 1.25, and the highest point above it is labelled at the top. The x labels show seconds.
- C6: fixed. Roster positions map to a palette order that spreads hues, so the 8 seed teammates get 8 distinct hue families. The view repaints when the roster in the snapshot changes, so the Overview legend and the Leaderboard always agree.
- C7: fixed. A manual window plots the probe as Actual and draws the green step from the probe value to the override value at Now, with the tooltip `Manual override · <probe> → <override>`.
- C8: fixed. 1 row at 1280 and 1440 px. The URL is `:<port>`.
- C9: fixed. At 540 px and below the nav is a 3-column grid.
- C10: fixed. Long text clips at 12ch with a tooltip, cells are tighter, and the Role column is sticky with an edge shadow. Cost and State stay in the spec order (`docs/specs/telemetry-ui.md` line 980).
- C11: partly fixed. Sort headers, legend pills, text buttons, the `Top plan` chip and toast buttons are 44 px under `(pointer: coarse)`, and `?` is 44 px wide. Not fixed: the bars of the Teammate drawer trend chart. Reason: the bars sit a few px apart, so a 44 px hit area would overlap the next day. The same data is in the drawer tables.
- C12: fixed. The note shows `<current> / <threshold> tokens`. When the current context is not read, it uses the last plotted point. `Context unreadable` shows only when no point exists.
- C13: fixed. A pool with only scoped windows shows its worst scoped window (`7d gemini 10%`). An epoch reset time is unknown and never printed.
- C14: fixed, agreed by the orchestrator. `--mono: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace` and `--heading: ui-rounded, "SF Pro Rounded", system-ui, sans-serif`. No web fonts. Labels fit at 390 and 1280 px.
- C15: fixed on Overview (next to `Top plan`), Pools and Explore. Not added on System. Reason: System shows collector state, and the time range does not filter it.
- C16: fixed. An empty chart shows a centered note in a 160 px box. The spend card no longer stretches to the height of the pools rail.
- C17: fixed. 1 message: `No sessions match this selection.`
- C18: fixed. Numeric headers are right-aligned in every table, and `Export CSV` uses the outline style.
- C19: fixed. Every row of a table with text buttons has the button row height (48 px, 60 px on touch).
- C20: fixed. Every numeric Leaderboard column draws an in-cell bar.
- C21: fixed. The Actual line marks only the first reading and Now.

## Known gaps, decided earlier (not new findings)

- Explore offers the metric Events only with Time bucket columns.
  `/api/breakdown` has no events field.
- The Collector notices table shows `Last event (UTC)` in place of
  `Seen (UTC)`. All seeded rows show `—` in that column.

## Findings that block the TUI removal

These 3 findings must be fixed before the TUI is removed. Each one can make the
web UI, as the only display, hide data or give a wrong reading:

1. C1: the notices tables push the main Overview and System content thousands
   of pixels down when there are many unread sessions.
2. C3: a failed query tells the operator that the view is not built, and hides
   every other card.
3. C5: the tick chart clips its axis labels, so the reader misreads the scale by
   10 times.

C2, C4, C6, C7, C8, C9 and C10 are major and should go into the fix ticket, but
the TUI removal can continue without them. C11 to C21 are minor.

## Top 3 fixes by impact

1. Limit or group the notices tables (C1).
2. Replace the blank loading state and the "not built" error state with a
   loading frame and a retry message (C2, C3).
3. Use a fixed CSS pixel size for chart text and a label-width gutter (C4, C5).
