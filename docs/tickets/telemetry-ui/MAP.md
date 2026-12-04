# Map: telemetry web UI

Spec: `docs/specs/telemetry-ui.md`

| # | Title | Blocked by | Wave |
|---|---|---|---|
| 01 | [Add the shared fields, dimensions, types and test seams](01-shared-types-and-seams.md) |  | 1 |
| 02 | [Port the chart, table and format modules from the mockup](02-chart-table-format-modules.md) |  | 1 |
| 03 | [Record every launch attempt of horch spawn and horch fleet](03-record-invocations.md) | 01 | 2 |
| 04 | [Set and clear quota overrides from the CLI and the spawn gate](04-quota-overrides-cli.md) | 01 | 2 |
| 05 | [Query filters, series and breakdown over usage events](05-query-filters-series-breakdown.md) | 01 | 2 |
| 06 | [Query invocations and quota history](06-query-invocations-quota-history.md) | 05 | 3 |
| 07 | [Query sessions and the detail of 1 session](07-query-sessions.md) | 05 | 3 |
| 08 | [Tail, prune and backfill invocations in the collector](08-collector-invocations.md) | 03 | 3 |
| 09 | [Merge overrides, log quota history and share state from the collector](09-collector-overrides-shared-state.md) | 04, 07, 08 | 4 |
| 10 | [Serve the page, the assets and the snapshot from the collector](10-http-server-core.md) | 02, 09 | 5 |
| 11 | [Stream snapshots and accept overrides and refresh over HTTP](11-sse-and-writes.md) | 10 | 6 |
| 12 | [Serve the read API over the query engine](12-read-api.md) | 06, 10 | 6 |
| 13 | [Print and open the telemetry URL at fleet start](13-start-wiring.md) | 10 | 6 |
| 14 | [Build the UI shell: chrome, filters, URL state and live updates](14-ui-shell.md) | 10 | 6 |
| 15 | [Build the Overview view](15-view-overview.md) | 11, 12, 14 | 7 |
| 16 | [Build the Pools view and the Set usage modal](16-view-pools.md) | 11, 12, 14 | 7 |
| 17 | [Build the Teammates view and the Teammate drawer](17-view-teammates.md) | 12, 14 | 7 |
| 18 | [Build the Sessions view and the Session drawer](18-view-sessions.md) | 11, 12, 14 | 7 |
| 19 | [Build the Explore view and the CSV export](19-view-explore.md) | 12, 14 | 7 |
| 20 | [Build the System view](20-view-system.md) | 11, 14 | 7 |
| 21 | [Test the invocation log and the overrides end to end](21-e2e-invocations-overrides.md) | 03, 04 | 3 |
| 22 | [Test the HTTP API, SSE, security and start wiring end to end](22-e2e-http-and-start.md) | 11, 12, 13 | 7 |
| 23 | [Run the browser pass over the live UI](23-browser-pass.md) | 15, 16, 17, 18, 19, 20 | 8 |
| 24 | [Critique the visual design at 3 widths and 2 themes](24-design-critique.md) | 15, 16, 17, 18, 19, 20 | 8 |
| 25 | [Fix the browser and design findings](25-fix-ui-findings.md) | 23, 24 | 9 |
| 26 | [Remove the terminal screen](26-remove-tui.md) | 13, 21, 22, 25 | 10 |
| 27 | [Document the web UI, the overrides and the invocation log](27-documentation.md) | 26 | 11 |

## Waves

- Wave 1: 01, 02
- Wave 2: 03, 04, 05
- Wave 3: 06, 07, 08, 21
- Wave 4: 09
- Wave 5: 10
- Wave 6: 11, 12, 13, 14
- Wave 7: 15, 16, 17, 18, 19, 20, 22
- Wave 8: 23, 24
- Wave 9: 25
- Wave 10: 26
- Wave 11: 27

## Critical path

01 -> 05 -> 07 -> 09 -> 10 -> 11 -> 15 -> 23 -> 25 -> 26 -> 27

## Shared file owners

Each file below is in more than 1 ticket. Each pair of owners has a blocking
chain, so 1 ticket edits the file at a time.

| File | Owners in order |
|---|---|
| `crates/horch/src/main.rs` | 04, 13, 26 |
| `crates/horch/Cargo.toml`, `crates/horch-core/tests/nfr.rs`, `scripts/check-deps.sh`, `Cargo.lock` | 10, 26 |
| `crates/horch/src/cmd/recipes.rs` | 03, 13 |
| `crates/horch/src/cmd/telemetry/mod.rs` | 01, 04, 10, 13, 26 |
| `crates/horch/src/cmd/telemetry/screen.rs` | 01, 10, 11, 26 |
| `crates/horch-core/src/telemetry/mod.rs` | 01, 05 |
| `crates/horch-core/src/telemetry/store.rs` | 01, 05, 07, 09 |
| `crates/horch-core/src/telemetry/collect.rs` | 01, 08, 09 |
| `crates/horch-core/src/telemetry/invocations.rs` | 01, 03, 08 |
| `crates/horch-core/src/routing/quota_override.rs` | 01, 04, 09 |
| `docs/specs/telemetry.md` | 26, 27 |

## Open questions

None.

The tickets correct 5 points of the spec that the code contradicts. No point
needs a decision.

1. `node --check <file>.js` accepts a broken ES module when no `package.json`
   exists. Ticket 02 writes a check that fails on it.
2. `golden_prompts.rs` is in `crates/horch-core/tests/` (ticket 13).
3. The worktree steward starts in the same process, and `set_var` is forbidden,
   so it sets `settings.invoked_by` on its context (ticket 03).
4. Mockup D uses inline styles, which the CSP of section 6.2 blocks (tickets 02
   and 14).
5. Section 8.2 does not name the SPC-02 viewer test, ADR 0160 or
   `docs/testing-and-gates.md` (ticket 26).
