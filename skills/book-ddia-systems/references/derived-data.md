# Derived data: batch and stream

## Source of truth

Keep one authoritative store. Treat caches, search indexes, reports and other views as derived: anything derived must be rebuildable from the source.

Dual writes (application code that sends one update to both stores) drift apart when one write fails. Instead write once, to the source, and let change data capture read the database log and push each change to every other store. Trade-off: derived stores lag the source a little.

## Batch or stream

- Input with an end: batch job.
- Input that never ends: stream job.
- Tables and streams are two views of the same thing. Replaying a change stream in order produces the table; the stream is the table's history.
- Log compaction keeps only the latest value per key, so a new consumer can rebuild current state without replaying everything.
- **Event sourcing** (each change is kept forever as an event that is never edited): you get a full history for audits, and any view can be rebuilt. Trade-off: schema evolution of old events is work, and read views lag.

## Making each message count once

A crash can cause any message to be processed again. The effect is applied exactly once only when both of these hold:

1. **Replay-safe input**: the source can redeliver from a known position, and processing a redelivered message gives the same result.
2. **Repeat-safe output**, by one of these:
   - The write is idempotent and cannot undo a newer write. Incrementing a value is not idempotent. Setting a value is, but a replayed older set can restore stale state, so replay in source order, or store the source version with the value and skip a write older than the stored version.
   - The output is committed in the same transaction (or a coordinated commit) as the consumer offset or checkpoint.
   - The receiver records the message id atomically with the effect, and skips ids it has already recorded.

A checkpoint or a list of seen ids is not enough on its own: a crash after an external write but before the checkpoint or id is saved repeats the write.

## Windows

- Tumbling: fixed length, no overlap.
- Hopping or sliding: fixed length, overlapping.
- Session: closes after a gap with no activity.
- Global: one window covering the whole stream.

Late events:

- A watermark tracks how far event time has advanced.
- An allowed-lateness period accepts stragglers.
- Events that arrive after that period are routed to their own side output and kept, not discarded.

## Lambda or single path

A lambda design keeps batch and streaming pipelines side by side, so two code bases must produce equal results. One stream pipeline that can replay its input is simpler when exactly-once effects are available. Trade-off: replaying history through the stream path can be slow for large backfills.
