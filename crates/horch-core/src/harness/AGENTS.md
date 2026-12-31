# harness

## Purpose

One adapter per agent CLI that a worker can run (claude, codex, OpenCode, pi, Prime, Antigravity), what each CLI accepts, and the launch flow that turns a teammate file into a command line.

## Ownership

- `mod.rs`: `HarnessKind` (`claude`, `codex`, `opencode`, `pi`, `prime`, `antigravity`, and `none` for the smoke fake)
- `capabilities.rs`: one `Capabilities` constant per kind
- `claude.rs`, `claude_plugins.rs`, `codex.rs`, `opencode.rs`, `pi.rs`, `prime.rs`, `antigravity.rs`, `none.rs`: the adapters
- `codex_hooks.rs`: the vetting of the hooks and of the project config of a Codex pane before its launch
- `claude_project.rs`: which project files a Claude pane may load
- `launch.rs`: the launch flow and `FORBIDDEN_ENV`. It writes the `spec.json` of the hooks at each launch and resume, and passes the path in `PrepareRequest::hook_spec` and in `LaunchEnv::hook_spec` (`None` when the pane has no record). `launch/hc_status.rs`: the harnesses that report their status under hc. `launch/discovery.rs`: the session id after a launch, and the typed prompt of a resume. `launch.rs` re-exports their public items, so callers use `harness::launch::`
- `pane_sandbox.rs`: the record of what a sandboxed Claude pane with `horch_access: full` may do, `<state root>-broker/<record id>.sandbox.json`. `run_flow_code` writes it from the launch settings before the agent starts. A setting with no form for the check is recorded as a refusal with its reason. `pane_check.rs`: `PaneCheck` starts a program in `codex sandbox` with the rights of that record, for a parent that works for its pane. `CheckCommand::in_codex` starts one for a Codex pane
- `trust.rs`, `update.rs`, `cooldown.rs`, `inventory.rs`: trust entries, CLI updates, the release cooldown and the `agent-list` inventory

## Local Contracts

- Each real kind has 1 adapter file and 1 `Capabilities` constant. Code outside `harness/`, `roster/validation.rs` and `roster/validation/` reads a capability and never matches a `HarnessKind` variant (`arc_10_harness_match_only_in_harness`, [ADR 0018](../../../../docs/adr/0018-harness-capabilities-record-what-each-cli-accepts.md))
- One builder per agent derives every launch from the teammate file ([ADR 0036](../../../../docs/adr/0036-one-builder-per-agent-derives-every-launch-from-the-teammate-file.md))
- `FORBIDDEN_ENV` in `launch.rs` names `ANTHROPIC_API_KEY`. No launch passes it to an agent. A launch removes it in `Harness::build_command`, and `launch::agent_command` removes it again
- An adapter command that is not a launch also runs without it: `opencode session list`, the Codex catalog command, the Prime status command, the `agy` and the Codex hook listing, and the updater. Each has a `mut_09_*` test
- A hook of a project or of its plugins never runs in a pane without the operator's approval. `prepare` checks this in the pane, and the pane prints 1 line for what it switched off:
  - Claude: no project file starts a command or names a host. `claude_project.rs` adds `--setting-sources user` when a settings key is not in `SAFE_KEYS`, when `.claude/skills/` has a plugin folder, when a skill, a command or an agent has `hooks` or `mcpServers` in its front matter, or when 1 of these files does not parse. It finds the skills of subfolders with 1 git listing for each repository inside the project, and a listing starts no program that a git config names. The pane then loads no project instructions, rules or skills, so `--append-system-prompt` names the instruction files to read. A file that appears after the start is not checked
  - A teammate with `sandbox:` takes only the keys `deny` and `ask` of `permissions` from a project, and no `allowed-tools` or `permissionMode` from the front matter of a skill, a command or an agent. Any other one adds `--setting-sources user` too. A rule of the operator goes in `~/.claude/settings.json`, which still loads
  - A new entry in `SAFE_KEYS` needs a test that it starts no command, and its reason in `docs/live-checks/hooks-claude.md`
  - Antigravity: `agy --output-format json -p "/hooks"` lists the hooks (limit 20 s). `agy models` runs first (limit 20 s), because `agy -p` without a login opens a Google sign-in page ([ADR 0067](../../../../docs/adr/0067-usage-limits-are-read-only-through-each-harness-client.md)). Each hook outside `~/.gemini/config` gets `"enabled": false` in a folder that `--add-dir` passes. horch also reads the project hook files, because the listing hides a project hook that has the name of an operator hook
  - Codex: `codex app-server` lists the hooks (limit 30 s), and `-c hooks.state={...}` switches off each hook that is not approved. When the listing fails, `features.hooks=false` switches off all hooks, and `telemetry/hook_runs.rs` gets 1 `error` of the id `vet`. No launch passes `--dangerously-bypass-hook-trust` ([ADR 0283](../../../../docs/adr/0283-project-hook-files-require-vetting.md))
  - pi keeps `--no-extensions`, and OpenCode keeps `--pure`
- No other project file starts a command in an unattended agy, Codex or pi pane. The evidence for each rule is in `docs/live-checks/project-files.md`:
  - Antigravity: `agy` has no switch for the MCP servers of a project, and it starts a server that has `"disabled": true`. So `agy` does not start when `mcp_config.json` in a customization folder, or `mcp_config.json` or `mcp.json` in a plugin of one, holds more than an empty `mcpServers`. horch compares the text and does not parse it, because `agy` reads comments, any case and duplicate keys. The check goes up to the repository root, or to `/` outside a repository
  - Codex: when the folder or a folder above it has a `.codex/config.toml` that is not the operator's own, `codex app-server` answers `config/read` (limit 20 s) with the keys of each layer. Each MCP server of the project gets a harmless `command` or `url` and `enabled=false`, with dotted `-c` keys: an inline `mcp_servers={...}` removes the pairs of horch. Codex does not start when a key is not in `SAFE_PROJECT_KEYS`, when a server has the name of a server of the operator or of horch, or when Codex cannot read the file. Do not switch a project to `untrusted` with `-c`: the TUI then stops at a prompt
  - Codex also does not start when a project folder that it loads has rules in `.codex/rules/`, or when the project config changes between the first check and the end of the hook listing (`CheckedProject::ensure_unchanged`)
  - pi: every launch passes `--no-approve`. It drops `.pi/` and keeps `AGENTS.md`
  - A message names the file and the key, and never a value. The error text of Codex quotes the file, so horch does not print it
  - A new entry in `SAFE_PROJECT_KEYS` needs a live test that it starts no command, and its reason in `docs/live-checks/project-files.md`
- `agy` does not start when horch cannot prove that a hook is off: `agy` has no login, the listing fails or times out, a hook file sets `enabled`, has the Agent Plugins format or is not JSON, or a project hook has the name of an operator hook
- `Harness::launch_refusal` gives the reason of such a refusal before the pane exists, so that `horch spawn` starts the fallback. The default is `None`
- An agent that asks for trust (`trust::asks_for_trust`) does not start in an unattended pane when horch cannot record the trust of the workdir. `launch::trust_workdir` gives the reason. A caller of `run_flow` sets `LaunchRequest::attended` to `true` only when a person is at the pane ([ADR 0035](../../../../docs/adr/0035-horch-writes-the-missing-harness-trust-entry-before-launch.md))
- An adapter installs the horch hooks of a pane from `LaunchEnv::hook_spec`: `hooks::adapter::native_commands` gives each native event of the spec and its command, and the adapter puts them in the config of its CLI. In a Codex pane they are `-c hooks.<Event>=[...]` pairs after the `args` of the teammate, and `vet_hooks` trusts only these exact commands. In a Claude pane they are the last entries of the lists in the settings overlay. A `settings` file of a teammate gets them only when the pane also has a skills bundle, and the pane prints 1 line when they are off
- Claude and Codex also install a native `SessionStart` hook on Unix from the child pane's worker or record ID. This hook uses `horch hook session-start` and works without a policy hook spec
- In an `agy` pane the horch hooks are 1 entry `horch-<8 hex digits>` in the `hooks.json` of the `--add-dir` folder, beside the project hooks that are off. `prepare` writes that file again with a new name at each launch and resume, because a project can switch off a hook whose name it knows
- A pi pane gets the hooks through a 2nd extension, `assets/pi/horch-hooks.ts`, only when its spec has a native event. `prepare` puts the command of each event in `HORCH_PI_HOOKS` as JSON. The extension must catch each error, because an error in `tool_call` blocks the tool in pi, and it stops the runner after 15 s, because pi has no limit. It sends the runner only the tool name, the command and the path, and never file content
- The claude command line is built in a fixed flag order, and a Claude pane gets 1 settings overlay ([ADR 0015](../../../../docs/adr/0015-claude-command-line-is-built-in-a-fixed-flag-order.md), [ADR 0016](../../../../docs/adr/0016-claude-panes-get-one-settings-overlay-that-sheds-ambient-state.md))
- A Codex launch overrides config with `-c` pairs, and a Codex pane gets a private `CODEX_HOME` ([ADR 0023](../../../../docs/adr/0023-codex-fleet-launches-override-config-with-c-pairs.md), [ADR 0024](../../../../docs/adr/0024-codex-panes-get-a-private-codex-home.md))
- A folder of the state root that holds a program, a config which horch or a later pane reads, a socket of horch, or records that horch acts on without a check of who wrote them (`mail`, `messages`, `telemetry`) is in `READ_ONLY_STATE_DIRS` in `codex.rs`, which closes it to a Codex write pane and to a sandboxed Claude pane with `horch_access: full` ([ADR 0273](../../../../docs/adr/0273-a-record-about-a-pane-is-checked-before-horch-uses-it.md)). A new one goes there too, or under the data root ([ADR 0290](../../../../docs/adr/0290-programs-that-horch-installs-live-in-the-data-root.md))
- The profile of a Codex pane denies no read: a profile that denies one keeps each plain `horch` command of the pane in the sandbox (`a_pane_denies_no_read_so_codex_runs_its_plain_horch_commands_outside_the_sandbox`). So a secret of horch is never in a file that a pane can read. The key of the telemetry page comes from a Unix socket in `<state root>-broker`, and a sandboxed pane opens no socket there except its own broker ([ADR 0280](../../../../docs/adr/0280-a-page-gets-its-write-token-only-from-a-link-that-works-1-time.md))
- The task ledger is read-only in the sandbox of a Codex pane (`read_only_ledger` in `codex.rs`). A `horch` command of the worker briefing that writes the ledger needs an allow rule in `teammates/_base/codex-execpolicy.md`. A command that starts a program on the code of the worker gets no allow rule ([ADR 0270](../../../../docs/adr/0270-the-ledger-folder-is-outside-the-write-roots-of-a-codex-pane.md))
- A sandboxed Claude pane with `horch_access: full` reads the state root and the ledger folder and writes neither. It writes only the handoff folder of its workspace, and its only Unix socket is the broker of its parent. `close_horch_dirs` in `claude.rs` adds the denies, also for the Edit and Write tools, which the OS sandbox does not cover. A new grant for such a pane goes in the record of `pane_sandbox.rs` too, so that the check gets no more than the pane. No write rule of a check names a folder that the pane can replace: `PaneSandbox::check_rules` gives the rules of a check folder ([ADR 0275](../../../../docs/adr/0275-a-sandboxed-claude-pane-writes-the-ledger-through-its-parent.md))
- In a Codex write pane `.codex` of the project is read-only, and so is each git config of its repository, with those of its submodules (`read_only_git_config` in `codex.rs`). A later pane, git and horch read them outside the sandbox ([ADR 0025](../../../../docs/adr/0025-codex-write-panes-run-in-the-fleet-write-permissions-profile.md))
- A Codex pane, its check and its sweep reach the network only through the proxy of Codex (`proxied_network` in `codex.rs`). `network.enabled=true` without the proxy opens every Unix socket of the host, so a new sandbox form takes `proxied_network` too. `pane_check_args` switches the same proxy on, with only the domains of its Claude pane ([ADR 0142](../../../../docs/adr/0142-a-codex-pane-leaves-its-sandbox-by-an-exact-execpolicy-prefix-and-changes-mode-through-its-tui.md))
- Each `codex sandbox` that horch starts has its own empty `CODEX_HOME` and passes `CHECK_VARIABLES`, so no settings file changes its sandbox. Start one only through `CheckCommand::in_codex` or `PaneCheck` ([ADR 0088](../../../../docs/adr/0088-finish-keeps-a-passed-step-while-its-tree-stands-and-lands-by-fast-forward-under-a-lock.md))
- A fleet pane cannot start subagents of its own ([ADR 0055](../../../../docs/adr/0055-fleet-panes-cannot-start-subagents.md))
- horch mints the session id of a worker, or recovers it after launch ([ADR 0040](../../../../docs/adr/0040-worker-session-ids-are-minted-by-horch-or-recovered-after-launch.md))
- An agent CLI update runs under a host lock, is never killed, and waits out a 7 day release cooldown ([ADR 0029](../../../../docs/adr/0029-agent-cli-updates-run-under-a-host-lock-and-are-never-killed.md), [ADR 0030](../../../../docs/adr/0030-agent-cli-updates-wait-out-a-7-day-release-cooldown.md))
- `Capabilities.rules_channel` chooses how a teammate gets its language rules: `NativeFiles` (Claude) or `Prompt` (every other kind). The Claude mirror in `.claude/rules/horch/` changes no argv, no env and no settings file, and no launch oracle shows a diff for it ([ADR 0242](../../../../docs/adr/0242-claude-reads-language-rules-from-a-mirror-in-the-project-and-every-other-harness-gets-them-as-text.md))
- A change to a launch argv, env or settings file shows as a diff in `tests/oracles/launch/` or `tests/fixtures/harness/`. That diff means user-visible behavior changed

The "Harness" sections of `docs/adr/README.md` list the other decisions (0015 to 0040, 0196).

## Work Guidance

- To add an agent CLI, follow `docs/recipes/add-harness.md`
- When a caller needs to know what a CLI can do, add a field to `Capabilities` and read it there

## Verification

- `cargo test -p horch-core --test baseline_oracles` and `cargo test -p horch-core --test all -- harness:: harness_defaults::`
- `cargo test -p horch-core --test arch_scan`
- The tests of `horch-hooks.ts` in `pi.rs` need `node` on `PATH`
- Live, outside the gate: `scripts/live/harnesses.sh`. It uses the operator's logins and sends only dummy prompts
- Live, outside the gate, after a change to the hook checks or a new `claude` or `agy` version: `scripts/live/hooks-claude.sh --strict` and `scripts/live/hooks-agy.sh --strict`. The same for `codex`: `scripts/live/hooks-codex.sh --strict`. After a change to `horch-hooks.ts` or a new `pi` version: `scripts/live/hooks-pi.sh --strict`. After a new `agy`, `codex` or `pi` version: `scripts/live/project-files.sh --strict`. They use a fake model on localhost
- The step `offered-tools` of `hooks-agy.sh` fails for a new `agy` version or a new tool: record them in `tests/oracles/hooks/antigravity/offered-tools.json` and in `tool_of` of `src/hooks/adapter/antigravity.rs`

## Child KEYS Index

- None
