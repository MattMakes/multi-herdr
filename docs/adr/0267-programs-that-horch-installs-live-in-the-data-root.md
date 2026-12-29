# Programs that horch installs live in the data root

The state root is the shared work area of the fleet, so a sandboxed worker can
write it ([ADR 0025](0025-codex-write-panes-run-in-the-fleet-write-permissions-profile.md)).
The data root is outside every folder that a sandbox can write
([ADR 0024](0024-codex-panes-get-a-private-codex-home.md)). So the browser that
horch installs and the folder that `npx` runs in are in the data root, and the
folders of the state root that hold content for a later pane are read-only in a
sandboxed write pane.

## Consequences

- horch pins the version of the headless browser and the SHA-256 of its files.
  It keeps a download only when its files are the pinned ones.
- horch does not read, move or delete a browser that an older version kept in
  the state root. A Chrome of an older horch can still run from it.
- `npx` reads no package and no config of the project. An MCP server still runs
  in the folder of the pane, because it resolves relative file names there.
- A program that horch starts again, such as the supervisor of the shared Chrome
  or a watchdog, is always the horch that starts it. A record of the process
  before it only says what to stop, never what to run.
- `skills/` in the state root is not read-only: a sandboxed `horch skills path`
  writes there, and horch checks the digest of a skill at each call.
- A roster file outside `~/.config/horch/teammates` can come from a project. It
  names only MCP servers that a built-in teammate has, with the same value, and
  no `mcp_config_files`. Its `args` are empty or the ones that horch ships. horch
  does not load a file that breaks this rule. The rule also holds for `run`
  hooks ([ADR 0284](0284-one-hook-runner-with-thin-harness-adapters.md)) and for
  the other fields that can start a program or load code
  ([ADR 0273](0273-a-record-about-a-pane-is-checked-before-horch-uses-it.md)).
