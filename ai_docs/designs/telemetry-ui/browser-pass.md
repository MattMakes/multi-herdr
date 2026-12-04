# Browser pass: telemetry web UI (T-23)

Date: 2026-12-02 (UTC). Branch base: `fleet/telemetry-ui`. Reference: `ai_docs/designs/telemetry-ui/mock-d.html`. Spec: `docs/specs/telemetry-ui.md` sections 7, 8.1, 9.2 item 6.

## Method

- Browser: the shared headless Chrome 158 on `127.0.0.1:9333`, driven over CDP with `playwright-core` `connectOverCDP`. Own tab only. The tab is closed. No second browser was started. The Playwright MCP tools were not used.
- Collector: `target/debug/horch telemetry` on a scratch state directory seeded by `node crates/horch/ui-tests/seed.mjs` (35 days, 1153 events, 284 invocations, 284 sessions, 4 live panes, 2 fleets). `HORCH_TELEMETRY_PORT=0`, scratch `HORCH_LEDGER_DB`. The operator state directory was never used. Both collector pids (27619, then 43472 after the restart test) are stopped.
- Viewports: 1280x900 for functional checks. Widths 1920, 1600, 1440, 1280, 1100, 860, 540, 390 for the layout check. The mock was loaded in the same browser at 1280.
- Known gaps (decided by the operator, not counted as findings): Explore offers `Events` only with `Time bucket` columns (observed: columns list is `bucket` only). The Collector notices table shows `Last event (UTC)` in place of `Seen (UTC)` (observed).

## Summary

- 6 of 6 views render with the seeded data. Both drawers, the Set usage modal, filters, chips, brush, URL reload, theme, all shortcuts, CSV export, refresh, the SSE rules and the reconnect work.
- Console: 0 console errors and 0 warnings from the app during normal use. The only `error:` lines came from the negative tests I ran on purpose (403 from a bad token, 400 from a blank custom window, 404 from unknown paths). 0 CSP violations (a `securitypolicyviolation` listener ran through every view, both drawers, the modal and the tooltips). `requestfailed ... ERR_ABORTED` entries are in-flight fetches aborted by view changes and navigation. They are not console messages.
- Section 8.1: 42 rows checked. 41 pass, 1 fails (B1).
- 13 findings: 0 high, 2 medium, 11 low.

## Findings

Severity: high = a feature does not work, medium = a spec row or a user flow is wrong, low = polish or edge.

| id | severity | view | steps | actual | expected | file |
|---|---|---|---|---|---|---|
| B1 | medium | Teammates | Open Teammates. Read the `Share` column of the Leaderboard. | `Share` is the share of invocations (codex-terra 38 of 251 = 15.1%). No cost share exists in any view or in Explore. | Section 8.1 row `rollup_cells share` maps the TUI cost share (`row cost / total cost`) to the Leaderboard `Share`. | `crates/horch/ui/views/teammates.js:59` |
| B2 | medium | Any | Reload. Press `g`. Press `Shift+S` as a real key chord (key down `Shift`, then `S`). | The view stays the same. The `keydown` of the `Shift` key reaches `goTo`, matches no view and clears the pending `g`. `g` then `y` works. | Section 7.2 item 5: `g` then `Shift+S` or `y` opens System. | `crates/horch/ui/state.js` (`goTo`, `viewAfterG`) |
| B3 | low | All | Open `/` at 1280 and at 1440. | The `.connection` group (URL, status, Refresh, Light, `?`) wraps to a second row below the brand. At 1600 and above it sits in the first row. The mock keeps brand, centred nav and connection in 1 row at 1280. | Same single-row masthead as the mock at 1280. | `crates/horch/ui/styles.css:98,230` |
| B4 | low | Overview, Sessions | Open Overview at 1280. Open Sessions at 1280 and 1920. | The 12-column `Live panes` table overflows its card by 33 px at 1280 (the `State` column is cut and scrolls). The 13-column `Session records` table needs 1589 px: it scrolls at 1280 (423 px) and at 1920 (103 px). The mock tables fit at 1280. | The tables fit at 1280 without a horizontal scroll bar. | `crates/horch/ui/live.js:41-52`, `crates/horch/ui/views/sessions.js` |
| B5 | low | Overview | Open Overview on the seeded state. Set any filter. | `Collector notices` lists 205 rows (1 unpriced model and 204 unread sessions) with no cap and no paging. The page is 10,123 px tall at 1280. The rows ignore the global filters (still 205 rows with project, pool and teammate filters set). | A bounded card (for example the newest 20 with a count), as in the mock. | `crates/horch/ui/views/overview.js:183-201` |
| B6 | low | Overview | Read the last column of `Collector notices`. | `Last event (UTC)` shows `—` in every row, including the unpriced model row whose events have timestamps. The known gap covers only the header text. | A time for each row that has one. | `crates/horch/ui/views/overview.js:183,201` |
| B7 | low | Explore | `?view=explore&metric=tokens&cols=bucket&bucket=1h`, range 30d. | The table has about 720 time columns (1 per hour). No cap, no warning. The browser stays responsive but the table is unusable. | A cap or a warning for a bucket that gives more than a few dozen columns. | `crates/horch/ui/views/explore.js` |
| B8 | low | Explore | Export CSV with the default pivot (cost, teammate x project). | The CSV header holds raw project paths (`/Users/seed/repo/multi-herdr`). The table shows base names (`multi-herdr`). The file name, CRLF line ends and the toast (`Saved horch-telemetry-cost-teammate-project.csv · 8 rows · 432 bytes`) are right. | Same labels as the table, or a documented reason for raw ids. | `crates/horch/ui/views/explore.js` |
| B9 | low | Overview | Tab through the page. Focus a KPI tile or the stream graph layer. | The 6 KPI tiles carry `data-tip` and `aria-label` but have no `tabindex` and no role, so the definition never shows on keyboard focus. The stream graph layer takes focus (`tabindex="0"`) but shows no tooltip on focus. Bars and cells show their tooltip on focus (pass). | Section 7.2 item 6: each KPI definition shows on hover and keyboard focus. | `crates/horch/ui/views/overview.js`, `crates/horch/ui/app.js` (`tipOnFocus`) |
| B10 | low | Any | Load the page. Stop the collector. Start it again on the same port. Click `Mark exhausted` or `Refresh`. | The stream goes `reconnecting…`, then `disconnected` after 9 s, then `collector live` after 28 s (back-off up to 30 s). The page keeps the old `horch-token`. Every write returns 403: toast `Mark exhausted failed: forbidden`. Only a page reload fixes it. | Writes work after the reconnect, or the message tells the operator to reload. | `crates/horch/ui/app.js` (`start`, `metaContent`), `crates/horch/ui/api.js` |
| B11 | low | Overview, Pools | Read the `google` gauge and the `google` pool card on the seed. | The gauge subtitle prints `resets 1970-01-01T00:00:00Z`. The pool card lists duplicate windows (`7d · gemini` and `7d · argon` with identical values) and several `Reset passed` windows at 0%. The seed data is odd, but the UI prints an epoch date as if it were real. | An unknown or zero reset time shows `—`. | `crates/horch/ui/views/overview.js:92-100`, `crates/horch/ui/views/pools.js` |
| B12 | low | Pools | `Set usage` on `opencode-zen`. Choose `Custom`, type `3d`, value 12, `Save`. | The new window is labelled `4320m window` and `Resets —`. | Keep the label the operator typed (`3d`). | `crates/horch/ui/views/pools.js` (window label) |
| B13 | low | All | Open `/` at 540 px. | The nav scrolls horizontally and `System` is cut at the edge (`Syst`) with no scroll cue. | All 6 views visible or an obvious scroll cue. | `crates/horch/ui/styles.css:94` |

## Results of the fix ticket (T-25)

Checked in the shared Chrome on a seeded scratch state at 390, 768, 1280 and 1440 px in both themes, with 0 CSP violations. Each result has a node test where a test can cover it.

- B1: fixed. The Leaderboard column is `Cost share` (the `share` of `/api/breakdown`, row cost / total cost), and the Explore cost table has a `Cost share` column. The invocation share column is removed. Section 8.1 row 32 now passes.
- B2: fixed. A modifier key down (`Shift`, `Control`, `Alt`, `Meta`, `CapsLock`) keeps the pending `g`. A real `g`, `Shift`+`S` chord opens System in the browser.
- B3: fixed. The masthead is 1 row (72 px) at 1280 and 1440 px. The URL shows as `:<port>` with the full URL in a tooltip.
- B4: partly fixed. Live panes fits at 1280 px with no scroll bar. Session records still scrolls (1371 px needed at 1440, 1326 px shown) after text clipping and tighter cells. Reason: the spec fixes its 13 columns and their order (`docs/specs/telemetry-ui.md` line 980). The Role column is now sticky and the table shows a right edge shadow when it scrolls.
- B5: partly fixed. Overview notices group unread sessions by reason (1 row and a count for each reason) and show at most 10 rows with `Show all`. The page is 2,324 px tall at 1280 (was 10,123). Not fixed: the global filters on unread rows. Reason: `snapshot.unread[]` had no project, teammate or pool field. A Rust task added the fields, and a later UI task uses them.
- B6: not fixed. Reason: `snapshot.unread[]` had no `last_event_at` and `/api/breakdown unpriced[]` had no time field. A Rust task added the fields, and a later UI task uses them. A grouped unread row shows the newest last event of a live pane in the group when one is known.
- B7: fixed. The table shows the newest 48 time columns with the note `Showing the newest 48 of N time columns`. The Total covers all columns. The CSV keeps all columns.
- B8: fixed. The CSV uses the table labels (project base names) for dimension values. Time bucket columns keep the exact ISO start time.
- B9: fixed. The 6 KPI tiles take keyboard focus and show their definition on focus. A focused stream layer shows its tooltip.
- B10: fixed in the UI. After a 403 on a POST, the page reads the new token from `/` and retries once. Verified: restart on the same port, `Refresh` gave 403, then 200, with no error toast.
- B11: fixed. An epoch or missing reset time is unknown: `Resets —`, no `Reset passed`, no `1970` date. The duplicate `7d · gemini` and `7d · argon` windows are 2 scope models in the data, so both stay.
- B12: fixed. A window name in minutes shows in whole days or hours (`4320m` shows as `3d`). `Resets —` stays when no reset time was set.
- B13: fixed. At 540 px and below the nav is a 3-column grid, and all 6 views are visible at 390 px.

Observation (not a finding): `POST /api/refresh` took 5.6 s and 6.8 s on the seeded state, so the button reads `Refreshing…` for about 6 s. The button state and the `r` shortcut are correct. A real fleet can differ.

## Checks from the ticket (steps 3 to 5)

| check | result | note |
|---|---|---|
| View 1 Overview | pass | Hero stream graph, 5 pool gauges, 6 KPI tiles, `Top plan` chip, live table (4 rows), 35-day calendar (35 cells), notices. `Stack by` has 11 options and each one redraws. Layout differences: B3, B4, B5. |
| View 2 Pools | pass | 5 pool cards, burn-down charts with Actual, Ideal, Forecast, reset guide and the green manual step, top teammates, state legend, history table (30 rows). B11, B12. |
| View 3 Teammates | pass | Invocations per day, Leaderboard (12 columns, 8 rows, 88x24 sparklines), 8 trend cards, Sankey (800 wide, 31 paths), rhythm (168 cells). Coverage note shows at 30d and hides at 7d. B1. |
| View 4 Sessions | pass | Timeline (4 lanes, date input bounded to the data range), live table, records table (179 rows, search with focus kept). Day `2026-11-20` gives 2 lanes. A future day gives no error. B4. |
| View 5 Explore | pass | 7 metrics, row and column lists change with the metric, 5 buckets, 4 plot modes (URL `plot=bars/lines/heat`), sort, row click filters, CSV. B7, B8. |
| View 6 System | pass | Tick chart (80 points, each with a 9-phase tooltip), PID, version, uptime, tick count, policy (12 keys), data files, coverage line, unread table. |
| Session drawer | pass | 720 px at 1280, three 640x220 charts, Esc, `Close` and backdrop all close it. Facts, `Invocation record`, `Context unreadable` on the seed (no transcripts). |
| Teammate drawer | pass | 6 tiles, trend, Outcomes, Models, flow list, last 20 table, `Filter the page to this teammate`. `Ran as` opens the session drawer. In-drawer sort keeps focus. |
| Set usage modal | pass | Slider and number stay in sync, 240-char note, blank custom name returns the server 400 inline, 150 is blocked by the number input, success shows the toast, `Mark exhausted` shows an undo toast and undo works, `Clear override` works, a bad token shows a failure toast. |
| Filters | pass | `Time`, `Project`, `Pool`, `Teammate` selects, chips (`project: miner ×`), chip remove, `Esc` removes the newest filter 1 at a time. |
| Chips and cross-filters | pass | Legend pill, calendar cell (`date:`), pool name, Sankey ribbon (`requested:`), rhythm cell (`weekday` + `hour`), stacked bar, leaderboard row, `Top plan` chip, `Enter` on a focused mark. |
| Brush | pass | Hover tip `Nov 8 · $0.94`, drag makes a custom range plus a chip and a `Brush selection` option, `ArrowLeft` and `ArrowRight` move 1 day, chip removes it, 24-minute drag is accepted (minimum is 15 minutes). The brush SVG has no `role` (part of B9). |
| URL reload | pass | `range`, `from`/`to`, `filter`, `view`, `stack`, `metric`, `rows`, `cols`, `bucket`, `plot` survive a reload. Back and forward restore the view. Bad parameters fall back to defaults. |
| Theme | pass | `Light` sets `data-theme="light"`, saves `horch.telemetry.theme`, survives a reload, `Dark` returns. Background `rgb(243,240,251)` matches the token. |
| Shortcuts | pass except B2 | `/` focuses `#range`, `g o/p/t/s/e/y`, `r` (1 POST), `?` open and close, `Esc` closes a dialog, a drawer and the help, typing in a select blocks `g`. `Shift+S` fails (B2). |
| CSV export | pass | Real download, RFC 4180 CRLF, 10 lines, toast with row count and bytes. B8. |
| Refresh | pass | Button shows `Refreshing…` and is disabled, then returns. See the observation above. |
| SSE: no scroll jump | pass | 7 snapshot frames while the page was at scroll 400: scroll stayed 400. Sessions at 500: stayed 500. Drawer at 250: stayed 250. |
| SSE: no lost focus | pass | The focused sort button, the filter select and the search input kept focus. |
| SSE: no lost form input | pass | The modal note (`typing during sse`) and number (`61`) were kept across 4 frames. The sessions search text was kept. |
| SSE: in place | partly tested | The row and cell DOM nodes of the live table are the same objects after the frames. An external override change redraws only the Pools view (`local ok` to `local exhausted` and back within 4 s). A numeric change in a live cell could not be driven: the collector builds live metrics from transcripts and the seed has none. |
| SSE: reconnect | pass with B10 | See B10. |
| Console | pass | 0 errors, 0 warnings from the app. |
| CSP | pass | 0 violations. Response header `default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self' data:`. Unknown paths return 404 JSON. A POST without the right token returns 403. |
| Responsive | pass with B3, B4, B13 | No page overflow at any width. Stats 6, 3, 2 columns and hero 2, 1 columns at the spec breakpoints. Drawer is full width with radius 0 at 540. `prefers-reduced-motion: reduce` leaves 0 running animations. |
| Mock-d comparison | see B3, B4, B5 | Same views, cards, chart types (stream graph, gauges, calendar heat map, stacked bars, Sankey, rhythm heat map, bubble timeline, burn-down) and drawer content as the mock, plus the spec additions (`Role`, `Run / Plan`, `Refresh`, `?`, policy table). Not covered here: the mock heading shows the date range at the right of the heading, the live page shows the `Top plan` chip there on Overview and the range text on other views. |

## Section 8.1 rows

Result `pass` means the field is visible in the named place with the right value on the seed. Rows marked `n/e` also have a part the seed could not exercise.

| # | TUI field | result | where checked |
|---|---|---|---|
| 1 | Active fleet count | pass | masthead `2 fleets`, Live panes subtitle `2 fleets` |
| 2 | Live pane count | pass | masthead `4 live panes`, subtitle `4 of 4 panes`, Sessions `4 live panes` |
| 3 | UTC clock | pass | masthead `02:53Z`, brush footer in UTC |
| 4 | Mode | pass | `collector live` pill, System `Collector PID` 27619 |
| 5 | Group, window, project | pass | `Time`, `Project`, `Pool`, `Teammate` selects, `Stack by`, Explore |
| 6 | Pool name | pass | 5 gauges on Overview, 5 cards on Pools (`google` shown) |
| 7 | `5h` window % | pass | `google` card has `5h · gemini` and `5h · argon` windows |
| 8 | `7d` window % | pass | `claude` 93%, `codex` 50% gauge and `7d window` card |
| 9 | scoped window | pass | `claude` `7d · fable` 98% card and gauge subtitle |
| 10 | state and colour | pass | badges ok, tight, exhausted (after Mark exhausted), legend of 6 |
| 11 | resets | pass | `Until reset`, `Resets Dec 4 14:00Z`, gauge subtitle (see B11) |
| 12 | headroom/h | pass | `Headroom / hour` 0.12% on `claude` |
| 13 | zen note | pass | `no signal · public work only` on gauge and card |
| 14 | windowless error, reason, no reading | pass | `local`: `pi and ollama answer` / `No quota signal · …` |
| 15 | LIVE project | pass | `Project` column shows `miner`, `infra` (base name) |
| 16 | role and `>via` | pass | Sessions records show `>codex-sol` badges (tip `Ran as codex-sol`) |
| 17 | model | pass | `Model` column and drawer |
| 18 | phase | pass | `Phase` column and drawer |
| 19 | plan | pass | `Run / Plan` column, drawer `Plan`, Explore `plan` |
| 20 | fresh | pass | `Fresh` 3,241 and `data-live` cells |
| 21 | cache read | pass | `Cache read` 187,634 |
| 22 | output | pass | `Output` 3,712 |
| 23 | cost and `*` | pass | `$0.12`, `$24.96*` with tooltip naming 137 unpriced events |
| 24 | tok/min | pass | `Tokens/min` 13,446 for `codex-terra-4` |
| 25 | idle flag and dim | pass | `Idle` rows have class `dim` |
| 26 | pool state flag | pass | `CLAUDE:TIGHT`, `CODEX:TIGHT`, `GOOGLE:OK` badges |
| 27 | row counter | pass | `4 of 4 panes in selection`, `179 matching sessions` |
| 28 | rollup windows | pass | `5h`, `Today`, `7d`, `30d`, brush (each range gave its own spend) |
| 29 | 6 groups | pass | `Stack by` (11 options) and Explore rows and columns |
| 30 | tokens | pass | Leaderboard `Tokens`, Explore `Tokens` |
| 31 | cost `$` | pass | hero, Leaderboard `Cost`, Explore `Cost` |
| 32 | share | **fail** | Leaderboard `Share` is invocation share, not cost share (B1) |
| 33 | cache hit | pass | Overview tile 98.3%, Leaderboard, Teammate drawer |
| 34 | `$/DONE` | pass | Overview tile `$0.14*`, Leaderboard, drawer |
| 35 | status and error line | pass (n/e) | pill, `Refreshing…`, toasts. The collector error notice row could not be triggered on the seed. |
| 36 | unpriced line | pass | 1 `Unpriced model` notice row (137 events, 6,235,271 tokens) and `*` tips |
| 37 | UNREAD | pass | 204 `Unread session` rows and the System `Unread sessions` table |
| 38 | `orchestrator_share` | pass | tile 13.4% |
| 39 | `cache_hit` insight | pass | tile 98.3% |
| 40 | `idle_spend_share` | pass | tile 4.0% |
| 41 | `top_plan` | pass | `Top plan telemetry-ui-plan` chip, click sets `plan:` filter |
| 42 | keys `g`, `w`, `p`, `r`, `?`, `Esc`, table scroll and selection, `q` and Ctrl-C | pass (n/a for `q`) | the shortcuts check (B2 for `Shift+S` only), sortable headers, row click opens the drawer. The collector pane keeps Ctrl-C. I stopped the collector by pid. |

## Not covered

- Live numeric cells updating in place on a real change (needs transcripts, not in the seed).
- `Load more` on Session records (179 rows is under the 200 limit).
- The collector error notice (`server.last_error` is null on the seed).
- Real fleet data volume. The seed has 4 live panes.
