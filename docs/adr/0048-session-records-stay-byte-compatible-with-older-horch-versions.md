# Session records stay byte-compatible with older horch versions

The on-disk session record, `LedgerRecordV1`, is the record shape from
before the execution refactor, field for field and in the same order, plus
optional keys that are skipped when empty. A record without the new keys
serializes byte-identical to before, and the struct accepts unknown keys, so
an old binary reads a new ledger and ignores what it does not know. The
reason is that a session recorded by any earlier version, the bash one
included, must stay resumable. The typed view `Execution` loses nothing: a
record converted to it and back is unchanged.

## Consequences

- `status` stays the legacy `"working"` or `"done"` string, and the typed
  status goes under a new key `state`. Every terminal state, a failed launch
  included, writes `"done"`, so an old reader never shows a failed launch as
  a live worker. Candidates and judges are written as kind `"worker"`,
  because every reader that predates those kinds treats them as workers.
- Fields are never reordered, and a field added later stays where it was
  first written, so existing ledgers keep their bytes.
- The teammate's name is still spelled `tier` on disk. The built-in
  teammates kept the old tier ids as their names so that old records still
  resolve.
- A record from before routing was recorded has none. It is rebuilt from the
  record's `via`, so such records stay resumable.
- Timestamps stay text in the UTC format the bash version wrote. Their
  lexicographic order equals their chronological order, which the record
  sorting relies on. A `session_id` of `""`, the bash spelling for none, is
  read as none and written back as `""`.
- The slug that turns a project path into a ledger file name works on bytes,
  exactly like the `tr -c 'A-Za-z0-9' '-'` of the bash version. The slug
  decides which file an existing ledger lives in, and a change would orphan
  every recorded session.
