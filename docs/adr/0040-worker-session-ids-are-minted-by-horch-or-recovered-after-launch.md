# Worker session ids are minted by horch or recovered after launch

A worker's resume handle is its harness session id. horch mints the id at
launch when the harness accepts one, and otherwise recovers it after launch
from the harness's own records for the workdir. Claude and pi take an id:
pi's `--session-id` creates the session if it does not exist, so a fresh
launch and a resume are the same flag with a different id. Prime has no
such flag, so horch gives it a session dir that only this launch writes,
and the session file that appears there is this worker's, with no
timestamps or project paths to disambiguate. Codex, OpenCode and
Antigravity mint their own ids, and horch recovers them.

Because an id can appear only some time after launch, a ledger record is
created before the id exists. Its session id is empty until known and is
filled in later, so a reader takes it from the ledger each time and does
not trust the value captured at launch.

## Consequences

- Discovery uses herdr's native session id for the pane first, else the
  harness's records for the workdir, newest first. It skips ids already
  claimed by another ledger record: concurrently spawned workers in the
  same directory would otherwise record the same session.
- `horch done` runs a last discovery attempt before it closes the pane,
  because the close kills the background discovery.
- Session directories are compared as written or after resolving symlinks.
  A herdr pane's cwd and the path an agent records can differ by `/var`
  versus `/private/var` on macOS, and a string compare would silently find
  nothing.
- Codex ids are harvested from the rollout files that codex writes. A file
  counts only when its name ends in a well-formed uuid, its head names the
  project dir as its cwd, and it holds the launch token in the submitted
  user message. The cwd keeps 2 projects' concurrent sessions apart, and
  the user-message rule skips the AGENTS and environment text that codex
  also records as user text.
- OpenCode has no rollout files and offers no way to supply an id.
  `opencode session list --format json` is the supported interface, and
  each record carries its directory and creation time. That tells one
  worker's session from another's without reading OpenCode's database.
- `agy --conversation <id>` with an id it does not know silently starts a
  different conversation, so horch cannot choose one. The id is recovered
  from agy's cache of the newest conversation per workspace, which has no
  per-entry time, so an entry written before this launch is taken as
  another worker's.
- Every time comparison against the launch marker allows for a coarse
  clock: a marker's mtime has whole-second resolution on some filesystems,
  so a session created in the marker's second would otherwise be missed.
