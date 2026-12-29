# pi compaction summaries come from a horch extension

horch loads `crates/horch-core/assets/pi/horch-compact.ts` into pi at each
launch with `pi --extension <path>`. The extension replaces pi's
model-written compaction summary with one built from the session alone: no
model call, no network, no file write, no environment read. pi still picks
the cut, and the newest part of the session stays verbatim. The extension
summarizes only the older part, and it keeps the `/compact` argument
(horch's keep-list, with the handoff path) word for word.

## Consequences

- The file has no imports, so it does not depend on pi's package names,
  and it uses only erasable TypeScript syntax, because node strips the
  types in the tests.
- A failure degrades and loses nothing. When the hook fails, or when the
  file cannot be installed, pi writes its own summary.
- The extension lives under the state root, named by a digest of its
  content. A new horch version writes a new file, so the file of a live
  pane never changes under it.
- A Codex pane can write the state root. So the install makes the file
  hold exactly the embedded bytes with private modes, and replaces
  anything else (other bytes, a link, another mode) through a rename.
