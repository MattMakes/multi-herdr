# 04: Build the pure journal query and its Markdown

<!-- horch-ticket: 1 -->
**Persona:** primary `opus`, fallback `backend-developer` · **Parallel:** yes
**Kind:** feature
**Review:** full
**Check:** `cargo test -p horch-core --test all -- telemetry_journal:: && cargo test -p horch-core --lib -- routing::policy::`
**Skills:** `tdd`, `codebase-design`
**Own:** `crates/horch-core/src/telemetry/journal.rs`, `crates/horch-core/src/telemetry/journal/`, `crates/horch-core/src/telemetry/mod.rs`, `crates/horch-core/src/telemetry/AGENTS.md`, `crates/horch-core/src/routing/policy.rs`, `crates/horch-core/tests/telemetry_journal.rs`, `crates/horch-core/tests/all.rs`, `GLOSSARY.md`

Spec: `docs/specs/work-journal.md` (Implementation Decision 5, Open Question 3, Testing Decisions item 2).

## Goal

A pure function takes `JournalInputs` (runs, tasks, workers, the latest progress events, session
records, hook events, operator-session summaries), a local `NaiveDate`, a `FixedOffset`, an
optional project filter and `now`, and returns a `JournalDay`. `JournalDay` serializes to JSON
and renders to Markdown. The function reads no disk.

## Steps

1. Write `crates/horch-core/tests/telemetry_journal.rs` first and register it in
   `crates/horch-core/tests/all.rs`.
2. Add `pub mod journal` to `telemetry/mod.rs`. Put the query in `telemetry/journal.rs` and split
   into `telemetry/journal/` only when a file grows past 1 concern.
3. Define the operator-session summary record of Decision 6 (`session_id`, `harness`,
   `generated_at`, `status`, `summary`, `error`) and its store: append to
   `<state root>/telemetry/journal-summaries-YYYY-MM.jsonl` (mode `0600`), load with
   latest-wins dedupe by `session_id`, prune at 400 days. Ticket 10 writes to it.
4. Day window: `[date 00:00, next date 00:00)` in the offset, as UTC. An entry belongs to the day
   when its active interval overlaps the window or when it has 1 event in the window. A future
   day is empty.
5. Correlation, in this order: `worker_id`, then `record_id`, then `session_id`. All attempts of
   1 task are 1 entry with every `session_id` in time order. Orchestrator workers attach their
   session ids to their run. Workers without a task go to "Standalone fleet sessions". A hook
   `session_id` that matches nothing is 1 operator session.
6. In flight and ended: a task is in flight when its status is `running` or `landing` or a
   worker is live. An operator session ends at a `session_end` event, or after 30 minutes of no
   event after a `turn_end`, or after 60 minutes without a `turn_end`. Add the 2 thresholds to
   `routing/policy.rs` as `policy.json` keys with these defaults. Queued tasks that never
   started are left out.
7. Fill the entry fields of Decision 5. `summary_source` is `model`, `prompt_fallback` or
   `pending`. Absent hook fields render as `-`. An open entry renders `in flight` for its end.
8. Project filter: exact canonical path, or case-insensitive base name. Drop runs with 0
   matching tasks.
9. Markdown sections: day header (date, offset, filter), **In Flight**, **Fleet Runs**,
   **Operator Sessions**.
10. Tests with offsets `-07:00` and `+09:00`: midnight spanning on both days and no other day; a
    3-attempt task is 1 entry; correlation with and without the horch env hints; project filter;
    the Antigravity idle close; a summary that failed shows the first prompt.
11. Docs: add `journal.rs` to `crates/horch-core/src/telemetry/AGENTS.md`. Add the terms
    **Journal** and **Journal entry** to the Telemetry section of `GLOSSARY.md`.

## Done when

The Check passes. The query runs with no file system access.
