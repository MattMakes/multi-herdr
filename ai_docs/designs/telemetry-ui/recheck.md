# Recheck: browser and design findings (T-56)

Date: 2026-12-02 (UTC). Branch base: `fleet/telemetry-ui` at `e1915018` (after T-25 and T-55). Inputs: `browser-pass.md` (B1 to B13), `critique.md` (C1 to C21), the done summaries of T-25 and T-55.

## Method

- Browser: the shared headless Chrome on `127.0.0.1:9333`, driven over CDP with `playwright-core` `connectOverCDP`. Each script used its own browser context and closed it. No second browser was started. The Playwright MCP tools were not used.
- Collector: `target/debug/horch telemetry` from this worktree on a scratch state seeded by `node crates/horch/ui-tests/seed.mjs` (1153 events, 284 invocations, 284 sessions). `HORCH_STATE_DIR` and `HORCH_LEDGER_DB` were scratch paths, `HORCH_TELEMETRY_PORT=0`. The B10 test restarted the collector on the same port. Both pids (93496, 8395) are stopped. The operator state folder was not used.
- Widths: 390, 540, 768, 1280, 1440 and 1920 px, dark and light, all 6 views. A touch pass (`pointer: coarse`) ran at 390, 768 and 1280 px. Each page was measured for document overflow, masthead height, hidden nav items, horizontal scroll boxes, the rendered size and clipping of every SVG text node, the smallest HTML text and target sizes. Screenshots were read for each finding.
- Console: the only errors were HTTP 503 `too many open streams`. My audit held up to 6 tabs open at the same time and passed the server's stream limit. This is a test artifact, not a finding.

## Summary

- 34 findings: 29 fixed, 4 not fixed with an accepted reason, 1 not fixed (C6).
- Open major or medium findings: **0** after the fix pass (see Fix results). Before the fix pass: 1 (C6, major).
- 1 fixed finding has a residual defect (R1 under C4, minor). 4 new minor findings (N1 to N4).
- New score: **24 of 30** (was 20). Verdict before the fix pass: **Needs 1 fix** (C6). After the fix pass: no open major or medium finding.

## Findings

Status: `fixed`, `not fixed`, or `accepted` (not fixed with an accepted reason).

| id | sev | status | evidence |
|---|---|---|---|
| B1 | medium | fixed | Leaderboard has `Cost share` (codex-terra 16.0%, local-pi 0.0%). Explore cost table has `Cost share`. No invocation share column. |
| B2 | medium | fixed | Real chord `g`, `Shift` down, `S`, `Shift` up opens `?view=system`. |
| B3 | low | fixed | Masthead is 72 px (1 row) at 1280, 1440 and 1920 px in both themes. URL shows as `:52197`. |
| B4 | low | accepted | Live panes fits at 1280 (1166 of 1166 px). Session records needs 1372 px at 1280 and 1440. Reason: the spec fixes its 13 columns. The Role column is sticky and shaded when the table scrolls. |
| B5 | low | fixed | Overview shows 3 bounded notice rows (unpriced, 2 unread groups). Filter `project:/Users/seed/games/miner` gives 15 unpriced events and 26 + 8 unread. System shows `Showing 20 of 34 rows`. Teammate and pool filters also cut the rows. |
| B6 | low | fixed | Every notice row has a time (`14:30`, `18:26`). System shows date and time. See N2 for the missing date on Overview. |
| B7 | low | fixed | `bucket=1h`, 30d: 48 time columns and `Showing the newest 48 of 715 time columns`. |
| B8 | low | fixed | CSV header `Teammate,multi-herdr,infra,miner,Total` uses the table labels. Toast `Saved horch-telemetry-cost-teammate-project.csv · 8 rows · 387 bytes`. |
| B9 | low | fixed | KPI tiles have `tabindex=0` and `role=group`. Focus on `Cache hit` shows its definition. Focus on a stream layer shows `Dec 2 · sonnet · $0.28`. |
| B10 | low | fixed | Collector stopped and started on port 52197. Status went `reconnecting…`, then live after 4.1 s. `Refresh` gave 403, then 200 on the retry. `Mark exhausted` gave 200 and the toast `Marked local exhausted`. |
| B11 | low | fixed | No `1970` text on Overview or Pools. 0 `Reset passed`. 6 windows show `Resets —`. |
| B12 | low | fixed | Custom window `3d` on opencode-zen shows `3d window` and `Resets —`. |
| B13 | low | fixed | 3-column nav grid at 390 and 540 px. 0 hidden nav items at every width. |
| C1 | major | fixed | Overview page is 2243 px at 1280 (was 10,152 at 1440). System shows 20 rows and `Show all 204`. |
| C2 | major | fixed | With the API delayed 5 s, the view shows its heading, intro and `Loading Teammates…`. A view change shows `Loading Fleet overview…`. |
| C3 | major | fixed | A 500 shows `Could not load Fleet overview: boom` and `Retry`. Retry loads the view. A drawer 500 shows `Could not load seed-283: boom` and `Retry`. No `not built` text. |
| C4 | major | fixed, residual R1 | SVG text renders at 12.8 px on all charts at all widths in the normal case. The session timeline shrinks to 12.4 px at 390 and 540 px to fit (design rule of T-25). Residual (minor): see R1. |
| C5 | major | fixed | Left gutter fits `808.3 ms`. y axis scales to the 95th percentile. Outlier labelled at the top (`1261.3 ms`). x labels show seconds (`18:33:36`). |
| C6 | major | **not fixed** | Problem 1 fixed: colors are stable from the first paint when the snapshot is late (3 s delay tested). Problem 2 not fixed: the roster order gives antigravity `c0` and sonnet `c9`. Both are purple: `#b8a0ff` / `#d697f6` dark (color distance ΔE 13), `#7755c9` / `#9543b9` light (ΔE 15). The critique flagged a pair at ΔE 18. The legend dots and the Session records swatches cannot be told apart. Next closest: opus and orchestrator (ΔE 21 dark, 22 light). Cause: `SPREAD` in `crates/horch/ui/format.js:60`. |
| C7 | major | fixed | codex 7d window: green step from probe 0.0% to override 50% at Now. No 0% point plotted for a missing history entry. |
| C8 | major | fixed | 72 px before the snapshot (`Waiting for the collector`) and after it (`2 fleets · 4 live panes · 18:45Z`). No page shift. |
| C9 | major | fixed | Same as B13. |
| C10 | major | accepted | Same as B4. Cost, Minutes and State are 1 scroll away at 1280 and 1440. Reason: spec column order. |
| C11 | minor | accepted | Under `pointer: coarse`, all buttons, sort headers, pills and chips are 44 px or more. Teammate drawer trend bars are 13.9 x 42.1 px. Reason: a 44 px hit area would overlap the next day, and the same data is in the drawer tables. Clickable table rows are 39 px tall and full width (WCAG 2.5.8 needs 24 px). |
| C12 | minor | fixed | Card shows `67,229 / 300,000 tokens` with 3 plotted turns. |
| C13 | minor | fixed | google gauge shows `7d gemini 10%`. |
| C14 | minor | fixed | `--mono: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace` and `--heading: ui-rounded, "SF Pro Rounded", system-ui, sans-serif`. Chrome renders Menlo for mono text. |
| C15 | minor | accepted | Range label on Overview (next to `Top plan`), Pools, Teammates, Sessions and Explore. Not on System. Reason: the range does not filter System. |
| C16 | minor | fixed | Empty spend card is 296 px with a 160 px centered note. The spend card no longer stretches to the pools rail. |
| C17 | minor | fixed | Empty Session records shows 1 message: `No sessions match this selection.` |
| C18 | minor | fixed | Numeric headers are right-aligned. `Export CSV` uses the control fill and the input border, not the accent. |
| C19 | minor | fixed | Last 20 invocations rows are 48 and 49 px (sub-pixel rounding). |
| C20 | minor | fixed | Every numeric Leaderboard column has an in-cell bar. See N1. |
| C21 | minor | fixed | The Actual line marks only the first reading and Now. |

## Residual and new findings

| id | sev | view | actual | expected |
|---|---|---|---|---|
| R1 | minor | System, tick chart | At 540 px, light, in the first minutes after a collector start, all tick chart text renders at 6.4 px. The startup outlier label (`6081.9 ms`) is end-anchored near the left edge. `fitChart` (`crates/horch/ui/app.js:578`) then halves the scale of the whole chart (`MIN_SHARE = 0.5`). The 1st audit run also saw `6931.5 ms` clipped at 390 to 768 px. It stops when the outlier leaves the 80-point window. | Place the outlier label inside the plot (start-anchored when the point is in the left half), so that 1 label cannot shrink the chart. Gate T3 then passes. |
| N1 | minor | Teammates, Leaderboard | At 1280 px the table needs 1256 px in 1166 px. The Trend column is cut at the right edge. It fits at 1440. The C20 bars made the columns wider. | The Leaderboard fits at 1280 px, as it did before C20. |
| N2 | minor | Overview, Collector notices | `Last event (UTC)` shows only `HH:MM` (`clock`). A row from an earlier day shows no date. System shows `2026-11-06 18:47`. | Show the date when the event is not from today, as System does. |
| N3 | minor | Masthead, 390 px | The `?` button wraps alone to a third row. The masthead is 263 px tall at 390 and 215 px at 540. | Keep `?` on the row with `Refresh` and the theme button. |
| N4 | minor | All, collector offline | If no snapshot ever arrives, colors fall back to the name hash. frontend-developer and orchestrator then get the same color (`rgb(166,220,136)`). | Part of C6. Use a roster from `/api/*` data when the snapshot is missing, or accept it as an offline edge. |

## Fix results

Checked in the shared Chrome at 390, 768, 1280 and 1440 px, dark and light, on a seeded scratch collector.

| id | status | result |
|---|---|---|
| C6 | fixed | New 21-color palette in each theme. Smallest CIEDE2000 distance of any pair: **21.8 dark, 21.2 light** (node test, minimum 20). Smallest contrast on bg, raised, panel and control: 3.10 in both themes. The roster position picks the color directly. Rendered seed teammates: smallest ΔE 21.8 dark, 21.5 light (was 13 and 15). |
| N4 | fixed | A name outside the roster gets the first free color after its hash, skipping roster colors and earlier fallback names. frontend-developer and orchestrator now get 2 colors with no roster and with a 1-name roster (node test). |
| R1 | fixed | Cause: a refit measured labels that the previous fit had hidden (`display: none`, zero box), so `fitChart` used the 0.5 floor. `fitChart` now shows all labels before it measures. With an end label forced hidden, a refit keeps 12.8 px at all 4 widths in both themes (was 6.4 px). |
| N1 | fixed | Leaderboard headers wrap. At 1280 px the table is 1166 of 1166 px with no scroll. Its minimum width is 1084 px. |
| N2 | fixed | `Last event (UTC)` shows `2026-11-06 18:47` for an earlier day and `16:42` for today, relative to the snapshot time (node tests). |
| N3 | fixed | At 390 and 540 px, `Refresh`, the theme button and `?` share 1 row. Masthead is 238 px at 390 px (was 263). |

## Score

| Axis | Before | Now | Reason |
|---|---|---|---|
| Intent | 4 | 4 | Each view answers its 1 question and follows mockup D. |
| Hierarchy | 3 | 4 | Notices are bounded. Overview is 2243 px at 1280. Main content leads on every view. |
| Craft | 3 | 4 | Chart text is 12.8 px, the masthead is 1 row, the tick axis is right. C6, R1 and N1 remain. |
| Specificity | 4 | 4 | All content is fleet data. |
| Restraint | 4 | 4 | 1 accent. The burn-down dots are gone. |
| Usability | 2 | 4 | Loading and error states work with Retry. All 6 views are reachable at 390 px. Writes recover after a collector restart. |

Total: **24 of 30** (was 20). No critical gate fails.

## Hard gates (changed from the critique)

| Gate | Before | Now |
|---|---|---|
| A5 44 px targets | fail (major) | pass under `pointer: coarse`, except the drawer trend bars (accepted, C11) |
| T3 nothing below 12 px | fail (major) | pass, except the transient tick chart case (R1, minor) |
| S2 loading, empty, error | fail (major) | pass |
| L2 no page overflow | pass | pass (`scrollWidth == innerWidth` on 72 pages) |

## Not covered

- Live numeric cells that update in place (the seed has no transcripts).
- `Load more` on Session records (179 rows, under the 200 limit).
- The collector error notice row (`server.last_error` is null on the seed).
- Widths 320, 375 and 414 px.
