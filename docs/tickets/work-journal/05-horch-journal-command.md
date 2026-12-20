# 05: Add the `horch journal` command and the disk loader

<!-- horch-ticket: 1 -->
**Persona:** primary `backend-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `cargo test -p horch --test all -- journal_cli:: && cargo test -p horch-core --test all -- architecture_doc:: arch_scan::`
**Skills:** `tdd`
**Own:** `crates/horch-core/src/telemetry/journal.rs`, `crates/horch-core/src/telemetry/journal/`, `crates/horch/src/cmd/journal.rs`, `crates/horch/src/cmd/mod.rs`, `crates/horch/src/main.rs`, `crates/horch/tests/journal_cli.rs`, `crates/horch/tests/all.rs`, `docs/architecture.md`

Spec: `docs/specs/work-journal.md` (Implementation Decision 7 "CLI `horch journal`", Testing Decisions item 6).

## Goal

`horch journal [--date <YYYY-MM-DD>] [--project <path-or-name>] [--json] [--watch]` prints 1
local day to stdout. It needs no running collector, and it never writes a Markdown file.

## Steps

1. Write `crates/horch/tests/journal_cli.rs` first and register it in `crates/horch/tests/all.rs`.
   Pin `HORCH_NOW` and `HORCH_TZ_OFFSET`.
2. Add a loader in `telemetry/journal/` that builds `JournalInputs` from disk: the task ledger
   opened read-only (an absent ledger gives empty fleet data), the session records, the
   `hooks-YYYY-MM.jsonl` months that overlap the day, and the summary store of ticket 04.
3. Add `crates/horch/src/cmd/journal.rs` and the subcommand in `main.rs` and `cmd/mod.rs`. The
   default date is the local today from `clock::now()` and the offset in `RuntimeContext`.
   A `--date` that is not `YYYY-MM-DD` is a typed error with a non-zero exit.
4. Print through the quiet-pipe stdout writer (ADR 0140). `--json` prints the `JournalDay`
   JSON. `--watch` prints the day again on a fixed interval until interrupted.
5. Tests: a fixture day with in-flight work, a run with tasks, an operator session and a
   midnight-spanning entry gives the expected Markdown; `--json` gives the JSON that
   `/api/journal` returns (ticket 11 reuses the fixture); `--project` filters; a bad `--date`
   fails; the temp dir holds 0 new `.md` files after each run.
6. Add the `journal.rs` row to the CLI table of `docs/architecture.md`, and add `journal` to its
   `telemetry` module row.

## Done when

The Check passes. `horch journal` works with no collector running.
