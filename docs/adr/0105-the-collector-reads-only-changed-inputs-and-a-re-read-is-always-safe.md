# The collector reads only changed inputs, and a re-read is always safe

A collector tick must stay cheap (NFR-02). Parsing every session-record file
took most of a tick, and so did opening every transcript of every record. So
the collector (`crates/horch-core/src/telemetry/collect.rs`) keeps a change
stamp per session-record file, per input and per directory, and reads only
what changed since the last tick.

An idle tick checks no settled session. A state root with 28,488 session records
kept 1 CPU core busy while nothing changed, because the cost grew with the
history. So the collector reads the ledger only when its `data_version` changed.
A fleet of 25 workers commits about 1 time per second, so even then it reads
only the rows of live and recent records at once, and all rows at most each
30 s. A session that is quiet and ended is checked again each 30 s.

`crates/horch-core/src/telemetry/readers.rs` holds 1 incremental reader per
harness. A reader copies usage fields only: no message text, tool input or
tool output ever leaves it (TEL-11). Every event carries an id that is stable
across re-reads, so reading an input twice (a restart, a rotation,
`horch cost` from offset 0) yields the same events, and the store drops each
event whose key `(agent, session_id, event_id)` it already holds. The id is
the harness's own message or response id. Where a harness gives none, the
reader derives it from the content or the byte offset.

Because a re-read is always safe, crash safety comes from order, not from
transactions. Events are appended to the store and synced first, and only
then is the cursor file replaced. A crash between the 2 re-reads some input
on restart. For the same reason a cursor starts over whenever it is unsure
where it stands.

## Consequences

- The inode is part of a stamp. It catches a rewrite by rename to the same
  length within 1 modification-time tick. An audit found a cache keyed by
  length and modification time only, and such a rewrite was missed.
- Stamps are taken before a poll, and kept only when the poll read to the
  end, so a write during the poll shows next tick and new data is never
  marked as seen. A directory is stamped before it is read, for the same
  reason.
- A change to an old, ended record or a late write to its transcript shows after
  30 s at most. A live session is checked at each tick. An event can leave a time
  window up to 30 s late.
- `data_version` changes only for a write by another connection, so the
  connection that watches the ledger must never write. When a read of the ledger
  fails, the last good rows stay.
- The split of the rows needs no index and no schema change, so old workers keep
  running.
- A session-record file that does not parse keeps its last good copy and is
  read again next tick, because a write may be in flight.
- OpenCode keeps its sessions in SQLite, so the collector stamps the database
  and its write-ahead log. An empty `-wal` counts as no log: the first
  read-only read of a WAL database creates one on Linux (sqlite 3.40), and a
  quiet tick then saved the cursors again.
- A cursor belongs to 1 input. Only complete lines are consumed. When the
  file's identity changes (a rewrite or a rotation) or the file shrinks below
  the offset, the cursor starts over at 0. Stable Rust has no file index on
  Windows, so there the creation time stands in for the inode.
- A harness can repeat or update a message after its first line: Claude
  repeats the message in flight with more tokens, and OpenCode updates a
  message row after it completes. The reader then adds a correction event
  `<id>+<n>`. A Claude cursor remembers only a few recent ids, because Claude
  writes 1 line per content block and repeats of 1 id are adjacent.
- The cursor file is rewritten whole whenever an input moves, so the
  collector drops the cursor of an input that is gone or of a session that
  ended and went quiet. This loses nothing: an input that grows again is read
  from the start, and the store drops the events it holds.
- The store refuses an event older than the retention window. Its dedupe key
  may be gone with its old event file, so a transcript re-read from the
  start would add it again as new.
- Events are stored per batch, so a first read of a large history holds 1
  batch in memory. A batch inside a read saves its cursors without a sync.
  That is safe after the events are synced: a power loss keeps the old
  cursors, or a torn file that loads as none, and both only re-read input.
- Claude Code nests subagent transcripts, so the Claude reader walks
  `<sid>/subagents/` to any depth. A flat glob missed them.
- Before Codex wrote `token_usage_record` lines (0.157), the reader takes
  the difference of consecutive running totals. Codex writes each total
  twice, and the repeat emits no event.
- Peak memory is part of NFR-02. The line buffer is reused from call to
  call, and the event table is sized once from the stored line count. Grown
  by doubling, each left its old blocks resident: macOS kept every freed
  block of more than 1 MB in its cache.
