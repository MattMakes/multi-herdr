# 07: Query sessions and the detail of 1 session

<!-- horch-ticket: 1 -->
**Persona:** primary `rust-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Check:** `cargo test -p horch-core --locked`
**Skills:** `tdd`, `rust-testing`
**Own:** `crates/horch-core/src/telemetry/query/sessions.rs`, `crates/horch-core/src/telemetry/store.rs`, `crates/horch-core/tests/telemetry_query_sessions.rs`

Spec: `docs/specs/telemetry-ui.md` (section 5.4 durations and per-turn context,
6.3 `/api/sessions` and `/api/session/<record_id>`, 9.2 item 3).

## Goal

`query_sessions` lists sessions with search, sort and paging, and
`build_session_detail` returns the turns of 1 session.

## Steps

1. Write `query_sessions` with the search fields, `live_only`, each sort key
   and the paging of section 6.3. Link each row to its invocation by
   `record_id`.
2. Add the single-session scan to `store.rs`: read only the event files from
   the record's start date to its end date, keep the events of that
   `record_id`, and sort by `(ts, index)`. A date-range bound is required,
   because a full scan is too slow.
3. Write `build_session_detail`: cumulative cost, `context_tokens` (null on a
   subagent turn), unpriced counts. It takes the context and the task as
   arguments and does no I/O. The server reads them (ticket 12).
4. A live session ends at `now`. A closed session uses `finished_at`, else its
   last event, else `updated_at`.

## Done when

Tests cover search on each field, each sort in both directions, live and closed
sessions, subagent turns, unpriced turns, a session that crosses midnight, and
an unknown record. The Check passes.
