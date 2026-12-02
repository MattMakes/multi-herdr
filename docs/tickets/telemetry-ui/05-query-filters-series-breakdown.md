# 05: Query filters, series and breakdown over usage events

<!-- horch-ticket: 1 -->
**Persona:** primary `rust-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `cargo test -p horch-core --locked`
**Skills:** `tdd`, `rust-testing`
**Own:** `crates/horch-core/src/telemetry/query.rs`, `crates/horch-core/src/telemetry/query/`, `crates/horch-core/src/telemetry/mod.rs`, `crates/horch-core/src/telemetry/store.rs`, `crates/horch-core/tests/telemetry_query_events.rs`
**Do not touch:** `crates/horch-core/src/telemetry/collect.rs`

Spec: `docs/specs/telemetry-ui.md` (sections 5.1 to 5.4, 6.3 `/api/series` and
`/api/breakdown`, 9.2 item 3).

## Goal

`query_series` and `query_breakdown` answer the 2 event routes from the
in-memory `Table`, as pure functions of their inputs and `now`.

## Steps

1. Create `query.rs` with the parts that all queries share: the key sets, the
   `Filter` parser (AND across keys, OR within a key, percent decoding, an
   error that names an unknown key), the time window, `Bucket` with `auto`, the
   UTC bucket floor, and the session duration and median functions.
2. Create `query/events.rs` with `query_series` and `query_breakdown`.
3. Create `query/invocations.rs`, `query/quota_history.rs` and
   `query/sessions.rs` with the query and response types of sections 5.4 and
   6.3 only. Tickets 06 and 07 add the functions, and then no later ticket
   edits `query.rs`.
4. Make the part of `Table` that a query needs readable from `pub` functions
   without a private-interface warning. Do not add a field to `Kept`.
5. Add the earliest-event date and the event file facts (count, bytes, first
   date) to `store.rs`, for `data_starts_at` and the System view.
6. No file under `telemetry/` may name `routing::decision`,
   `routing::balance` or `routing::eligible` (test `arc_23`).

## Done when

- Table tests cover all 6 metrics, all buckets, filters on each key, empty
  buckets, unpriced counts, 1-key and 2-key breakdowns, `median_minutes` and
  `cost_per_done`.
- `nfr_02_the_store_keeps_little_per_event` passes.
- The Check and
  `cargo clippy --workspace --bins --release --locked -- -D warnings` pass.
