# The ledger schema migrates forward in place from a frozen version 1, and its status words come from the model enums

`schema::migrate` brings a ledger file to `schema::VERSION` with 1 migration
per version, starting from version 1. Version 1 runs as a migration on
existing files, so its SQL text never changes: it keeps the words that version
1 wrote, and later versions add new words. The test `v1_text_is_pinned` pins
the length and the hash of that text. A file from a newer binary is used as
it is when its floor allows it, and refused otherwise
([ADR 0297](0297-an-older-horch-keeps-its-ledger-and-a-fleet-runs-from-the-folder-of-its-build.md)).

Ledger SQL never spells a status word. A query takes it from
`sql_words::word` or `sql_words::list`, built from the enums in
`taskledger::model`, so a word added to an enum reaches every reader. A
misspelled literal is valid SQL that matches 0 rows. A missing enum variant
does not compile.

Data of an older format comes forward the same way, without a change to its
source. `taskledger::import` imports the old JSON ledgers and lists the work
that never landed (`horch ledger unfinished`). The source files are never
changed, and the import is idempotent: a second import skips what it already
has.

## Consequences

- SQLite cannot change a `CHECK`. A migration that adds a status word builds
  the table again under its own name, copies its rows, drops the old table and
  renames.
- So a word that can grow avoids a `CHECK` list. `tasks.held_reason` and
  `workers.end_reason` are free text, and their words live in the `HeldReason`
  and `EndReason` enums, so a new word needs no table rebuild. A held task
  stays `queued` and records `held_reason` instead of taking a new status.
- An index comes with a migration and not with `Store::open`. An open is
  frequent, and it would need its own rules for the write lock and for a
  read-only open. An index exists only when a query that a timer repeats uses
  it and gets faster. It has `IF NOT EXISTS`, because a migration can run again
  after a step back
  ([ADR 0274](0274-the-ledger-can-go-1-schema-back.md)). An index on a column
  that is often empty is partial: SQLite used a whole one for a full scan, which
  made 2 queries slower.
- `attempt_floor` is the attempt count at the last operator requeue:
  `max_attempts` counts only the attempts after it.
- Foreign keys are off while `migrate` runs, because a rebuilt table has rows
  that point at it. The keys are checked before the commit and turned back on
  after it. `PRAGMA foreign_keys` is a no-op inside a transaction, so it is
  set before one.
- The migration takes the write lock (`BEGIN IMMEDIATE`) before it reads
  `PRAGMA user_version`: 2 processes that open a fresh file at once must not
  both create the tables.
- Before a migration, `schema::backup` copies the ledger beside it and keeps
  the newest `BACKUPS_KEPT` copies. The caller holds the write lock, so the
  copy is the state that the migration starts from. `VACUUM INTO` cannot run
  inside a transaction, so the copy runs on a second connection.
- A run fails to read its finish steps when the stored list holds a word that
  this binary does not know (`runs::Run::steps`). A finish step must never be
  skipped because an older or newer binary cannot read its name.
- The JSON import first copies every old record unchanged into `import_raw`,
  then maps each row to typed rows with `origin = 'import'`, where required
  fields are not enforced. A row that cannot be mapped keeps its raw copy with
  `map_error`.
- The import also copies each session ledger record into `session_records`.
  A record that the table has already keeps its row: a later write there is
  newer than the JSON file.
