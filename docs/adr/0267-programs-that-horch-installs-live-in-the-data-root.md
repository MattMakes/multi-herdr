# Programs that horch installs live in the data root

The state root is the shared work area of the fleet, so a sandboxed worker
can write it (ADR 0027). The data root is outside every folder that a sandbox
can write (ADR 0024). So the browser that horch installs and the folder that
`npx` runs in are in the data root, and the folders of the state root that
hold content for a later pane are read-only in a Codex write pane.

## Consequences

- The headless browser lives in `<data root>/browser-bin`. `install.rs` pins
  its version and the SHA-256 of its files for each platform. A download goes
  to `staging/` first and is kept only when its files are the pinned ones. To
  change `VERSION`, change `CONTENT` in the same change.
- horch does not read, move or delete a browser in `<state root>/browser-bin`,
  where older versions kept it. It installs the pinned one again. The old
  folder stays, because a Chrome of an older horch can still run from it.
- `npx` runs in `<data root>/npx` with `--prefix` set to that folder. It reads
  no package and no config of the project. An MCP server still runs in the
  folder of the pane, because it resolves relative file names there. On
  Windows it runs in `<data root>/npx`.
- The supervisor of the shared Chrome is always the horch that starts it. The
  record of the supervisor before it only says which process to stop. The
  telemetry collector uses the herdr of its own context in the same way. A
  replaced watchdog is the horch that replaces it (ADR 0083).
- A log of Chrome or of the supervisor is a new file with mode 0600.
- The folders of the state root that hold skills, extensions, prompts or
  config for a later pane are in `READ_ONLY_STATE_DIRS` in `codex.rs`. The
  profile of a Codex write pane keeps them read-only. The launch makes them.
  `skills/` is not in the list: a sandboxed `horch skills path` writes there,
  and horch checks the digest of a skill at each call.
- A roster file outside `~/.config/horch/teammates` names only MCP servers
  that a built-in teammate has, with the same value, and no
  `mcp_config_files`. Its `args`, also those of a harness default, are empty
  or the same list that horch ships for that harness. horch does not load a
  file that breaks this rule, and the warning names it. ADR 0258 has the same
  rule for `run` hooks, and ADR 0273 has it for the other fields that can start
  a program or load code.
