# 11: Serve `GET /api/journal` from the telemetry server

<!-- horch-ticket: 1 -->
**Persona:** primary `backend-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `cargo test -p horch --bin horch -- telemetry:: && cargo test -p horch-e2e --test all -- telemetry_ui_api:: telemetry_ui_security::`
**Skills:** `tdd`
**Own:** `crates/horch/src/cmd/telemetry/server/api.rs`, `crates/horch/src/cmd/telemetry/server.rs`, `crates/horch/src/cmd/telemetry/collector.rs`, `crates/horch-e2e/tests/telemetry_ui_api.rs`, `crates/horch-e2e/tests/telemetry_ui_security.rs`

Spec: `docs/specs/work-journal.md` (Implementation Decision 7 "Telemetry HTTP API", Testing Decisions item 7).

## Goal

`GET /api/journal?date=YYYY-MM-DD&tz_offset=<o>&filter=project:<path>` returns the `JournalDay`
JSON of the journal query. It sits behind the existing `Host` check.

## Steps

1. Write the tests first, in the `#[cfg(test)]` module of `api.rs` and in
   `crates/horch-e2e/tests/telemetry_ui_api.rs`.
2. Parse `date` (default: local today), `tz_offset` (`[+-]HH:MM` or minutes; default: the offset
   in `RuntimeContext`) and `filter` with the existing filter parser. A malformed value or an
   unknown filter key gives `400`.
3. For a day within 35 days, use the in-memory hook tail of ticket 09. For an older day, read the
   overlapping month files with the loader of ticket 05. Read task ledger rows read-only.
4. Tests: `200` with the JSON of the ticket 05 fixture; a day older than 35 days is served from
   disk; bad `date`, `tz_offset` and `filter` give `400`; a wrong `Host` gives the existing
   refusal (`telemetry_ui_security.rs`).

## Done when

The Check passes. `/api/journal` and `horch journal --json` return the same JSON for 1 day.
