# Current context is read from the transcript tail

Current context is the harness's own comparison number from the newest
completed response of 1 session, never a cumulative total (CTX-02).
`crates/horch-core/src/telemetry/context.rs` reads it from the tail of the
main transcript only, so a 160 MB transcript costs 1 window of 256 KiB
(CTX-26). A compaction marker can be anywhere in the file, so a small cache
per transcript keeps the markers found and the byte where the search
stopped, and each read searches only the new bytes.

## Consequences

- The marker cache is best effort. A read never fails, and never loses its
  reading, because the cache cannot be written (a sandboxed Codex worker). A
  cache that cannot be written costs 1 re-scan.
- OpenCode keeps its sessions in a database, not a file. Each read queries
  it through `sqlite3`, and the summary rows are the markers, so it uses no
  marker cache. The session id goes into the SQL text, so only `ses_`
  followed by ASCII letters and digits is accepted.
- A marker is found by plain byte search and accepted only when the line's
  top-level fields say so. A needle inside a string or in a nested object is
  not a marker.
- For Claude the context is the input side plus the output of the last
  `message` iteration when the line has iterations, because an advisor call
  is not the context.
- Codex names its model in the `turn_context` line before the usage, so only
  the Codex reader searches backwards for it. The other harnesses name it on
  the usable line.
- The reading says whether it is provisional. While a compaction is pending,
  only Claude has a figure: the post-compaction tokens that it writes into
  its marker. The other harnesses write a new reading at once.
