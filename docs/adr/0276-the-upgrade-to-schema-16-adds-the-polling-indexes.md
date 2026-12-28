# The upgrade to schema 16 adds the polling indexes

The watchdog, the mail courier, `horch ledger status` and the telemetry
collector repeat their ledger queries on a timer. Several of them read all of
`workers`, `checks`, `tasks`, `worktrees` or `outbox`. On a ledger of 407 MB
with 28,000 workers, 1 such read took 3 to 59 ms. The migration to schema 16
adds 9 indexes, and these queries then take 0 to 4 ms. An index is here only
when a repeated query uses it and gets faster. 4 of them are partial
(`WHERE <column> IS NOT NULL`): SQLite used a whole index on
`worktrees(task_id)` for a full scan, which made 2 queries slower.

The other place was `Store::open`, which could add each missing index:

- An open is frequent, and each one would have to look for 9 indexes. After
  the migration, an open looks only at the schema version and writes nothing.
- An open would need rules for the write lock, for 2 processes at once and for
  a read-only open. The migration already has them.
- `Store::open` would also reach a ledger that stays at its schema. That has no
  use here, because schema 16 is not released yet.

## Consequences

- The migration can run again after `horch ledger step-back`, so each index has
  `IF NOT EXISTS` ([ADR 0274](0274-the-ledger-can-go-1-schema-back.md)). The
  indexes stay after a step back, and horch 0.7.16 reads and writes the ledger
  with them.
- The indexes add about 0.9 s to the upgrade of that ledger and 7 MB to the
  file. The whole upgrade took 3.4 to 5.5 s, and a writer waited 3.4 s at most.
- An insert of a check row costs about 0.015 ms more.
- The tests in `store.rs` run the repeated functions, explain each query that
  they send, and fail when 1 of them reads a whole table. After schema 16 is
  released, a new index needs a new schema version.
- An index cannot serve a query that searches inside the JSON of a session
  record, or 1 that joins 2 columns with `OR`. Those still read whole tables.
