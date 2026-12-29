# One builder per agent derives every launch from the teammate file

`crates/horch-core/src/harness/launch.rs` turns a `Teammate` into an
agent-CLI command line, with 1 builder per agent shared by every caller.
Everything is derived from the teammate's frontmatter, and no call site
hard-codes launch flags. `horch worker` and `horch pane-launch` used to
build their own argv, which is how the orchestrator ended up with an effort
level and a model that appeared nowhere in any file.

## Consequences

- The prompt lands last on every harness, and nothing may swallow it: a
  briefing swallowed by an earlier flag is a pane that comes up with no
  instructions and no error. The claude builder orders its flags for this
  ([ADR 0015](0015-claude-command-line-is-built-in-a-fixed-flag-order.md)),
  and the rule holds for the codex orchestrator too, the 1 pane that
  launches codex with a model, an effort and a sandbox all at once.
- The environment that the harness adapter prepared (codex's private home,
  Prime's agent dir) is applied last, after every other layer, so it wins.
- Teammate files are committed, so their paths are written with `~` and
  are not bound to 1 home directory. horch expands a leading `~/` in plugin
  paths and in the values of a teammate's `env` block against the launch's
  home. The agent CLI starts without a shell, so nothing else expands
  them, and a tool such as asc refuses a relative config path.
- An `env` value that is exactly `{path_of:<tool>}` becomes that host
  tool's executable. When the tool is not found the variable is left out,
  so the launch still works and the CLI keeps what it inherits.
- A teammate's `env` block wins over the `env` of its harness defaults, and
  a value the builder set on the command wins over both.
- Under the `hc` pane host only Claude, Codex and Antigravity were measured
  to report their status transitions. horch refuses to spawn any other real
  harness there, because it could not report status.
