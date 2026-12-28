# An idle collector tick checks no settled session

A state root with 28,488 session records kept 1 CPU core busy while nothing
changed. Each tick read and parsed every session record from the task ledger,
searched the Claude project folders for each session with no transcript, and
built and hashed the snapshot again. The cost grew with the history, not with
the changes. [ADR 0106](0106-the-collector-reads-only-inputs-whose-stamp-changed.md)
covers files only, and session records moved into SQLite.

Now `SessionCache` keeps 1 connection open and reads the ledger only when
`PRAGMA data_version` or the identity of the file changed. It parses only the
rows whose text changed.

A fleet of 25 workers commits to the ledger about 1 time per second, so on a
busy ledger `data_version` changes at each tick. A read of all 28,911 session
rows and 28,131 worker rows at each tick then costs more than the rest of the
tick. So `RowCache` splits the rows. The warm rows are read when the ledger
changed: each live session, each live worker, each row whose record changed in
the last 24 h (`COLD_AFTER_H`), the newest row and each new row. The other rows
are cold. All rows are read again 1 s per 1,000 rows after the last full read,
and after 30 s at most (`COLD_WAIT_MAX_S`). A row count that does not agree with
the rows that were read starts a full read at once, so a deleted row disappears
at the next tick. This needs no new index and no schema change, so old workers
keep running. The recorded searches are read only when `SearchesMark`, the
newest search and the number of followed hits, changed.

`RecordChecks` keeps the result of each record. A
settled session is checked again after `SEARCH_AGAIN_S` (30 s), or at the tick
that reads a change of its record. A session is settled when its transcripts are
quiet for 10 minutes and it ended, or its record is older than 24 hours.

## Consequences

- A late write to the transcript of a settled session shows after 30 s at most,
  not at the next tick. A live session is still checked at each tick.
- A change to the record of a live session, or of a session that changed in the
  last 24 h, shows at the next tick. A change to the record of an older, ended
  session shows after 30 s at most.
- A check-in of a worker changes no record, so it builds no new snapshot.
- With no new input the collector uses the last snapshot again for up to
  `REBUILD_AFTER_S` (30 s), so an event leaves a time window up to 30 s late.
  A new event, record, unread row or quota reading builds the snapshot at once.
- `data_version` is read before the rows, so a write during the read shows at
  the next tick. It changes only for a write by another connection, so the
  connection of `LedgerWatch` must never write.
- When a read of the ledger fails, the last good rows stay and the next tick
  tries again.
- `ClaudeTranscripts` lists a project folder again when its modification time
  changed. A folder that changed in the last 2 s is always listed again,
  because a file system can give 2 changes the same time.
- The tests count rows, records, transcripts, searches and builds. They do not
  measure time (`crates/horch-core/tests/telemetry_idle_cost.rs`).
