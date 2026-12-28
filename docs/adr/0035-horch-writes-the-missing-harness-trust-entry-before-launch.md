# horch writes the missing harness trust entry before launch

Claude, Codex and Antigravity show a trust dialog on their first launch in
a folder, and a pane stopped at it does no work. So `ensure_trusted` in
`crates/horch-core/src/harness/trust.rs` reads the harness's trust store
and, before an agent starts, writes the 1 missing entry for the agent's
workdir. It writes only when the store does not trust the workdir or its
canonical form, so most launches write nothing.

The store is the operator's file and can hold tokens, so the write changes
as little as it can. It keeps every other key and value, edits the text
without re-serializing the file (a re-parsed float could change), and is
atomic: a temporary file in the same directory, with the store's mode,
renamed over the store. horch reads the store again just before the rename
and starts again when another process changed it, and reads it once more
after the write and fails when the workdir is still not trusted. A shape
horch does not fully understand is an error that says why, not an edit.

## Consequences

- horch never trusts `/`, the home directory or an ancestor of it, a
  relative path, a path that is not valid UTF-8 or a path that is not an
  existing directory. It never writes through a symlinked store, never
  changes an explicit Codex `trust_level = "untrusted"` (the operator's
  choice), and never creates a Claude or Antigravity store.
- The trust is written before the adapter prepares the launch: a Codex
  private home links the operator's `config.toml` as it is at prepare time
  ([ADR 0024](0024-codex-panes-get-a-private-codex-home.md)).
- horch holds the lock directory `<store>.lock` across the read and the
  rename, made exactly as proper-lockfile makes it. That is Claude's own
  lock on `.claude.json`, so horch's write and Claude's writes exclude each
  other.
- Codex and Antigravity write their stores without a lock, so there the
  lock only serializes horch with horch. A native write that lands between
  horch's last read and its rename is lost. 2 Codex sessions have the same
  exposure to each other.
- horch's temporary file has its own tag, different from Claude's, so the
  clean-up of a dead horch's leftover never removes Claude's files.
- Trust is exact-path in Claude and Antigravity: a parent folder's entry
  does not count, and horch trusts the root as written and its canonical
  form.
- For Codex horch only appends a `[projects."<path>"]` table and leaves the
  text before it byte for byte. It refuses a file with a multi-line string
  or a line that can define `projects` in another form, because an append
  could then make `config.toml` invalid.
- Only the verdict leaves the reader. A reason names the store file, never
  any of its content.
