# The claude command line is built in a fixed flag order

`claude_command` in `crates/horch-core/src/harness/claude.rs` builds every
Claude Code launch in a fixed order. `--mcp-config`, `--tools`,
`--allowedTools`, `--disallowedTools` and `--plugin-dir` are variadic in the
claude CLI: they keep consuming arguments until the next flag. The prompt is
a bare positional at the end, so a variadic flag that came last would
swallow it as 1 more config path or tool name, and the pane would come up
with no briefing and no error. A live probe lost the prompt this way. So
every variadic flag goes first, and a flag that takes exactly 1 value
(`--model`, which is always present) fences them off from the prompt.

## Consequences

- The teammate's escape-hatch `args` sit right before the prompt. A
  variadic flag at the end of `args` would eat the prompt, and
  `Roster::check` warns about that case.
- Teammate `tools: []` means "no tools" and maps to `--tools ""`. Leaving
  the flag out would give claude its full default tool set.
- Declared `mcp_servers` always come with `--strict-mcp-config`. Strict
  mode makes `--mcp-config` the whole truth and not an addition, so an
  empty `mcp_servers` means exactly 0 MCP servers. Without it the
  operator's own MCP servers would still load.
- Teammate files are committed, so they hold no secrets: a server that
  needs an API key belongs in `mcp_config_files`, which points at a file
  the operator owns.
- Claude Haiku 4 has no effort setting, and claude refuses `--effort` for
  it. A `--model` override can land a Haiku 4 id on a teammate whose file
  sets an effort, and dropping the effort is better than failing the
  launch.
- The teammate's `system_prompt` text is written under the state root in a
  file named by the first digits of its SHA-256. The name follows the
  content, so the file of a live or resumed pane never changes under it
  when the prompt text is edited.
