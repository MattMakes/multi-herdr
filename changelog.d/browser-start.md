- horch starts only a browser that it installed itself. It pins the version
  of `chrome-headless-shell`, checks the SHA-256 of the files and keeps them
  in `~/.local/share/horch/browser-bin`. The first use after the upgrade
  downloads it again (about 110 MB). You can delete the old folder
  `~/.local/state/horch/browser-bin` when no older horch runs.
- `horch browser mcp` and `horch browser binary` run `npx` in a folder of
  horch, so they use only the pinned packages and your own npm config.
- A Codex worker can no longer write the folders of the state root that hold
  skills, extensions and config for other panes.
- A teammate file outside `~/.config/horch/teammates`, for example in
  `HORCH_TEAMMATES_DIR`, can name only the MCP servers of a built-in teammate
  and no `mcp_config_files`. horch prints a warning and uses the built-in
  teammate instead. Move such a file to `~/.config/horch/teammates`.
