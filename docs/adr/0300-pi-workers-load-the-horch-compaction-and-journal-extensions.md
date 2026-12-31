# pi workers load the horch compaction and journal extensions

A pi launch is `pi --model <pattern> --thinking <level> -- "<prompt>"`
(`crates/horch-core/src/harness/pi.rs`). It loads these 2 extensions, both passed
with `--extension` after `--no-extensions`, in this order: horch's
compaction extension, then horch's journal extension. When the teammate has native
hooks, the hook runner extension ([ADR 0284](0284-one-hook-runner-with-thin-harness-adapters.md))
loads between them. The journal extension
reports the hook events of the work journal through `horch hook record --harness pi`
(ADR 0299), so a spawned pi worker reports them with no opt-in and no worker
action. Nothing else is discovered: a fleet worker with 1 narrow job should
not inherit a project's extensions or the operator's skills
(`push_isolation_args`). The operator's `~/.pi/agent` is not read or
written. pi's `--session-id` creates the session if it is missing, so horch
mints the id and nothing is discovered after launch.

Both extensions are compiled into horch and written at launch to
`<state root>/pi/extensions/<name>-<hex>.ts`, mode `0600`, where `<hex>` is
taken from the SHA-256 of the file content. The journal extension holds the
horch path and the `--record-id`, `--worker-id`, `--role` and `--state-dir`
of its pane, so each pane gets its own file, and a launch with the same
content reuses the file.

## Consequences

- The Rust build of Prime (0.10.0) refuses every tool selection flag and
  `--no-extensions`, `-e` and `--extension` with "Unknown option" and exit
  1. Prime 0.10.0 loads no extensions anyway. So `push_tool_args` and
  `push_isolation_args` emit those flags only for pi, and the roster check
  rejects `tools:` and `disallowed_tools` on a Prime teammate. Prime gets no
  journal extension.
- When horch cannot write an extension, the launch goes on without it and
  prints 1 line. Without the journal extension, the pane shows in the
  journal from the task ledger and the session records only.
- The extension files are not removed when the pane closes. The journal
  extension adds 1 small file per pane under `<state root>/pi/extensions/`.
