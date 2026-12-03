# Issue triage 26: cli-telemetry-view-main

The operator changed the scope of this ticket to triage only. The code change for #436 and #437 is saved as a patch and is not on this branch.

## #435 VALID

Evidence:

- `crates/horch/src/cmd/telemetry/view.rs:885` `pool_paragraph` still colours the state at `(43, 55)` in the table form and at `COMPACT_STATE..COMPACT_STATE + 12` in the compact form.
- `crates/horch/src/cmd/telemetry/mod.rs:240` `COMPACT_STATE` is the literal `32`.
- Today the offsets match the formatters. In `window_row` and `no_window_row` (`mod.rs`), the widths before the state are 14 + 8 + 7 + 14 = 43. In `zen_row`, they are 14 + 29 = 43. In `pool_compact`, they are 13 + 4 + 5 + 4 + 5 + 1 = 32.
- No test checks that the coloured span is the state. A change of a column width in `mod.rs` colours the wrong characters, and no test fails.

Change: none

Worth fixing: yes
Value: low
Effort: small
Reason: The defect is latent, but the fix is in `crates/horch/src/cmd/telemetry/mod.rs`: `pool_table` and `pool_compact` must return the state span with each line, which changes about 40 lines in `mod.rs`, `quotacmd.rs` and their tests.

## #436 VALID

Evidence:

- `crates/horch/src/cmd/telemetry/view.rs:462` `pool_lines` still passes `only = &[quota::POOL_GOOGLE]`.
- The removal condition of the issue is true: a probe for the Google pool exists. `crates/horch-core/src/routing/quota_probe.rs:476` calls `probe_google` in `probe_all`. Commit `e3611a38` ("probe the google pool", 2026-10-20) added it, and it is an ancestor of `877421c`.
- `horch quota` calls `pool_table(..., &[])` at `crates/horch/src/cmd/quotacmd.rs:38`, so the 2 views still disagree.

Change: none on this branch.

Worth fixing: yes
Value: medium
Effort: small
Reason: The special case is obsolete because the probe exists, and the fix removes the `only_with_reading` parameter from `pool_table` and `pool_compact` so the screen and `horch quota` list the same pools.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/26.patch

The patch contents for #436:

- `view.rs`: `pool_lines` calls the formatters without `only`. It removes the import `horch_core::routing::quota`, which becomes unused.
- `mod.rs`: it removes the parameter `only_with_reading` from `pool_table` and `pool_compact`. It removes the test `google_pool_row_only_with_a_reading_on_the_screen`, which tested the removed filter.
- `quotacmd.rs:38`: 1 call site.
- 6 golden files in `crates/horch/tests/golden/telemetry-*.txt` get the line `google        no reading`. No other golden line changes.
- New test `cmd::telemetry::view::tests::the_screen_lists_the_google_pool_without_a_reading`. It fails without the fix and passes with it.

## #437 VALID

Evidence:

- `crates/horch/src/main.rs:465` `GridCommand` still has `#[allow(clippy::large_enum_variant)]`.
- The large variant is `GridCommand::Ledger { command: cmd::taskledger::LedgerCommand }`.

Change: none on this branch.

Worth fixing: yes
Value: low
Effort: small
Reason: Boxing the ledger variant removes an enum-wide suppression in about 20 lines, so clippy flags the next large variant.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/26.patch

The patch contents for #437:

- `main.rs`: it removes the `#[allow]` and changes the field to `Box<cmd::taskledger::LedgerCommand>`. The dispatch passes `*command`.
- `main.rs`: `Command::watched` cannot match through a `Box` with `matches!`, so it becomes a `match` with the same result. The existing test at `main.rs:1701` covers `ledger watch` and `ledger path`, and it passes.
- `clippy::large_enum_variant` is the regression guard. Without the box, the Check fails when the `#[allow]` is removed.

With the patch applied, `cargo test -p horch` exits 0 (440 passed, 2 ignored) and `cargo clippy -p horch --all-targets -- -D warnings` exits 0.

## Outside my scope

- `crates/horch/src/cmd/telemetry/mod.rs:83` `pool_table` builds its header with the same pad widths as `window_row`, `no_window_row` and `zen_row`, but each function repeats the widths as literals. `zen_row` writes 8 + 7 + 14 as `pad("no signal", 29)`.
