# Durable and bounded file I/O goes through fsx

Every write that must survive a crash goes through
`crates/horch-core/src/fsx.rs`. `write_atomic` writes a temp file in the
same directory, syncs it, renames it over the target, then fsyncs the
parent directory so that the rename itself is on disk. `create_immutable`
is the write-once variant for content-addressed files. The same module
reads the settings files that a repository or the operator controls
(`read_regular_bounded`), without blocking and without unbounded memory.

## Consequences

- `create_immutable` writes a temp file and hard-links it to the target.
  The link is atomic and fails when the target exists, so a reader sees no
  file or the whole file. A reader once polled the judge's `output.json`
  between its create and its write, parsed an empty answer and ran the judge
  again. An existing file with the same bytes is accepted, and one with
  other bytes is a conflict.
- A private file gets its mode from `open` on unix, so it never exists with
  umask permissions. A temp file gets its mode set again after the create,
  because the umask may have cleared bits that the caller asked for.
- `read_regular_bounded` opens the file non-blocking, requires a regular
  file and reads at most a fixed limit. A FIFO planted at a settings path
  then opens at once and is refused, and does not make horch wait for a
  writer.
- Windows cannot open a directory for sync, so the directory fsync is a
  no-op there.
