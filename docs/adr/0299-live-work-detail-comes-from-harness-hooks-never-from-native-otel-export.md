# Live work detail comes from harness hooks, never from native OTel export

The work journal needs live detail of each session: the last tool, the last prompt and
when the session last acted. 2 sources can give it: the native OpenTelemetry export of
a harness, or the hooks and extensions of a harness. horch uses only hooks. A harness
hook runs `horch hook record --harness <h>` (`crates/horch/src/cmd/hook.rs`), and that command
appends 1 event to the hook log of ADR 0298.

Native OTel export is rejected for 3 reasons:

- To turn it on or to send it to horch, horch must change the OTel settings of the
  harness. That disturbs any OTel setup the operator already runs.
- Claude OTel drops the 5m/1h cache split and the thinking tokens, so it cannot replace
  the transcripts as the token source (`docs/specs/telemetry.md` D1).
- Claude OTel stamps personal identity (`user.email`, account ids) on each record.

A hook runs inside the turn of the harness, so `horch hook record` fails open. It reads at most
256 KiB of stdin, finishes within 500 ms, and always exits `0`. On any failure it writes
the no-op stdout of the harness: `{}` for an Antigravity event that is not `Stop`,
`{"decision":"allow"}` for Antigravity `Stop`, and nothing for Claude, Codex and pi. It
never opens SQLite, contacts `herdr`, takes a `DirLock`, starts a child process or uses
the network. `HORCH_HOOK_SKIP=1` makes it write the no-op stdout before it reads stdin.

## Consequences

- horch never adds, changes or removes an OTel key in a harness file, never runs an
  OTLP receiver and adds no OTel crate.
- A harness without a hook for an event (Antigravity has no `SessionEnd`) shows that
  event from the task ledger and the session records.
- A hook event that is late, broken or over budget is lost without a message. The
  journal then has less live detail, and the turn of the harness is never blocked.
- `horch hook record` runs before the normal start of `horch`: it skips the report socket,
  the pending-mail reminder and the watchdog restart, because each of those can block
  or start a process.
