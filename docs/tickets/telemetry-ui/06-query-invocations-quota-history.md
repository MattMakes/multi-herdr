# 06: Query invocations and quota history

<!-- horch-ticket: 1 -->
**Persona:** primary `rust-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Check:** `cargo test -p horch-core --locked`
**Skills:** `tdd`, `rust-testing`
**Own:** `crates/horch-core/src/telemetry/query/invocations.rs`, `crates/horch-core/src/telemetry/query/quota_history.rs`, `crates/horch-core/tests/telemetry_query_invocations.rs`

Spec: `docs/specs/telemetry-ui.md` (sections 5.2 invocation keys, 5.3, 5.4, 6.3
`/api/invocations` and `/api/quota/history`, 9.2 item 3).

## Goal

`query_invocations` answers the 5 modes, and `query_quota_history` answers the
history route, as pure functions of rows and `now`.

## Steps

1. Write `query_invocations` for `series`, `breakdown` (1 and 2 keys), `flows`,
   `rhythm` and `rows` (sort, direction, limit, offset). `teammate` is an alias
   for `ran_as` when it is present, else `requested`.
2. Count every attempt: `series` and `breakdown` totals include refused and
   failed rows. Pass `complete_since` through unchanged.
3. Write `query_quota_history` with the pool, window and scope filters.
4. Reject an unknown key, mode, sort, or a 3-key `by` with an error that names
   the value.

## Done when

Table tests cover each mode, the 2-key pivot, pagination at the limits, UTC
weekday and hour edges, and an empty input. The Check passes.
