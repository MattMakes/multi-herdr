# No child process horch starts receives ANTHROPIC_API_KEY

Nothing in a fleet uses `ANTHROPIC_API_KEY`. This is the operator's rule
in `AGENTS.md`. Every `claude` run signs in with the operator's claude.ai
subscription login. The shell that starts a fleet can export the key, and
the key can be invalid or billed, so horch removes it from every child
that it starts, also when the `env` block of a teammate names it.

## Consequences

- `FORBIDDEN_ENV` in `crates/horch-core/src/harness/launch.rs` lists the
  variables that no agent CLI and no pane command receives.
- `crates/horch-marketplace` removes the key from every git child with a
  list of its own. Git never needs the key.
- The fake agent CLIs of `crates/horch-e2e` record a violation when the
  key is present, so an end-to-end test fails on a leak.
