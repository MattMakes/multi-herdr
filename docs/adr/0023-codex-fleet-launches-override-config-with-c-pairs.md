# Codex fleet launches override config with -c pairs

The codex launch command in `crates/horch-core/src/harness/codex.rs` sets
the settings a fleet pane needs as `-c key=value` pairs on the command
line. A pair applies to 1 launch and leaves the operator's `config.toml` as
the operator wrote it. Fleet panes must reach their briefing without
startup dialogs, so every launch switches off the update check and resumes
in the current folder, and the permissions profile of a pane
([ADR 0025](0025-codex-write-panes-run-in-the-fleet-write-permissions-profile.md))
is defined the same way. Trust for hooks is a separate step
([ADR 0283](0283-project-hook-files-require-vetting.md)).

## Consequences

- When multi-agent is off, horch writes a copy of codex's live model
  catalog that pins every model to the v1 multi-agent protocol, and points
  the launch at it. Codex otherwise exposes v2 collaboration tools even
  when `features.multi_agent=false`. When the catalog cannot be written,
  the launch goes without one and does not reuse an older copy: Codex can
  auto-update between launches, so that file may no longer match it.
- horch reads the operator's codex config as 1 launch reads it:
  `config.toml`, and for `-p <name>` the `<name>.config.toml` layered over
  it. Codex 0.163.0 refuses `-p <name>` while `config.toml` holds
  `[profiles.<name>]` or a top-level `profile`, so horch reads neither.
- The reader is a line scanner, not a TOML parser, because the project
  takes no TOML crate.
