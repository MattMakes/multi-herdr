# harness

## Purpose

One adapter per agent CLI that a worker can run (claude, codex, OpenCode, pi, Prime, Antigravity), what each CLI accepts, and the launch flow that turns a teammate file into a command line.

## Ownership

- `mod.rs`: `HarnessKind` (`claude`, `codex`, `opencode`, `pi`, `prime`, `antigravity`, and `none` for the smoke fake)
- `capabilities.rs`: one `Capabilities` constant per kind
- `claude.rs`, `claude_plugins.rs`, `codex.rs`, `opencode.rs`, `pi.rs`, `prime.rs`, `antigravity.rs`, `none.rs`: the adapters
- `launch.rs`: the launch flow and `FORBIDDEN_ENV`
- `trust.rs`, `update.rs`, `cooldown.rs`, `inventory.rs`: trust entries, CLI updates, the release cooldown and the `agent-list` inventory
- `hooks.rs`: the horch hook entries of Claude, Codex and Antigravity, the pi journal extension (`assets/pi/horch-journal.ts`), and the opt-in install, remove and status of each

## Local Contracts

- Each real kind has 1 adapter file and 1 `Capabilities` constant. Code outside `harness/` and `roster/validation.rs` reads a capability and never matches a `HarnessKind` variant (`arc_10_harness_match_only_in_harness`, [ADR 0018](../../../../docs/adr/0018-harness-capabilities-record-what-each-cli-accepts.md))
- One builder per agent derives every launch from the teammate file ([ADR 0036](../../../../docs/adr/0036-one-builder-per-agent-derives-every-launch-from-the-teammate-file.md))
- `FORBIDDEN_ENV` in `launch.rs` names `ANTHROPIC_API_KEY`. No launch passes it to an agent. A launch removes it in `Harness::build_command`, and `launch::agent_command` removes it again
- An adapter command that is not a launch also runs without it: `opencode session list`, the Codex catalog command, the Prime status command and the updater. Each has a `mut_09_*` test
- The claude command line is built in a fixed flag order, and a Claude pane gets 1 settings overlay ([ADR 0015](../../../../docs/adr/0015-claude-command-line-is-built-in-a-fixed-flag-order.md), [ADR 0016](../../../../docs/adr/0016-claude-panes-get-one-settings-overlay-that-sheds-ambient-state.md))
- A Codex launch overrides config with `-c` pairs, and a Codex pane gets a private `CODEX_HOME` ([ADR 0023](../../../../docs/adr/0023-codex-fleet-launches-override-config-with-c-pairs.md), [ADR 0024](../../../../docs/adr/0024-codex-panes-get-a-private-codex-home.md))
- `codex::model_catalog` reads the Codex model catalog once per process for each `codex_bin` path, and caches the result, an error too. A test that must not run Codex sets `env.bins.codex` to a path that does not exist
- A fleet pane cannot start subagents of its own ([ADR 0055](../../../../docs/adr/0055-fleet-panes-cannot-start-subagents.md))
- horch mints the session id of a worker, or recovers it after launch ([ADR 0040](../../../../docs/adr/0040-worker-session-ids-are-minted-by-horch-or-recovered-after-launch.md))
- An agent CLI update runs under a host lock, is never killed, and waits out a 7 day release cooldown ([ADR 0029](../../../../docs/adr/0029-agent-cli-updates-run-under-a-host-lock-and-are-never-killed.md), [ADR 0030](../../../../docs/adr/0030-agent-cli-updates-wait-out-a-7-day-release-cooldown.md))
- A horch hook entry runs `<horch> hook --harness <h> ...`. That command is the horch signature: remove finds and deletes only entries with it. An opt-in install records `<state root>/hooks-install-state.json` and a backup in `<state root>/hooks-backups/`, both `0600`, so that remove restores the file byte-equal when the operator did not edit it. No hook code reads or writes an OTel key, `~/.pi/agent/settings.json` or Codex `config.toml`
- A spawned Claude, Codex (Unix) or pi worker gets the horch hook entries at launch, with no opt-in. Each hook command carries `--record-id`, `--worker-id` and `--role` of the pane when it has them (`claude::hook_identity`, `LaunchEnv::hook_args`), and `--state-dir`:
  - Claude: the entries are merged into the 1 `--settings` overlay. A teammate settings file is read and sent inline with the entries
  - Codex: the entries are written to `<private CODEX_HOME>/hooks.json` (`0600`). The operator's `hooks.json` is not linked; it is merged in only when `inherit_plugins` is true. Every Codex launch passes `--dangerously-bypass-hook-trust`. Windows Codex workers get no hooks ([ADR 0028](../../../../docs/adr/0028-windows-codex-fleet-rules-go-in-the-shared-rules-file.md))
  - pi: a 2nd `--extension` loads `<state root>/pi/extensions/horch-journal-<hex>.ts` after the compaction extension ([ADR 0234](../../../../docs/adr/0234-pi-workers-load-the-horch-compaction-and-journal-extensions.md))
  - OpenCode, Prime and Antigravity launches get no hooks. An Antigravity worker reports hooks only when the operator ran `horch hooks install`
- A change to a launch argv, env or settings file shows as a diff in `tests/oracles/launch/` or `tests/fixtures/harness/`. That diff means user-visible behavior changed

The "Harness" sections of `docs/adr/README.md` list the other decisions (0015 to 0040, 0196).

## Work Guidance

- To add an agent CLI, follow `docs/recipes/add-harness.md`
- When a caller needs to know what a CLI can do, add a field to `Capabilities` and read it there

## Verification

- `cargo test -p horch-core --test baseline_oracles` and `cargo test -p horch-core --test all -- harness:: harness_defaults::`
- `cargo test -p horch-core --test arch_scan`
- Hook entries and opt-in round trips: `cargo test -p horch-core --lib -- harness::hooks::`
- Live, outside the gate: `scripts/live/harnesses.sh`. It uses the operator's logins and sends only dummy prompts

## Child KEYS Index

- None
