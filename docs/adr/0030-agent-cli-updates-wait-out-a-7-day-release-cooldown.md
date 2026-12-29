# Agent CLI updates wait out a 7 day release cooldown

The agent CLI update step installs a release only once it is 7 days old.
`HORCH_UPDATE_COOLDOWN_DAYS` changes the number
(`crates/horch-core/src/harness/cooldown.rs`). A new release is the moment
a hijacked package does its harm, and most are caught and pulled within
days. The rule works at 2 levels: the CLI itself, and what its updater
installs with it.

## Consequences

- Before an updater runs, horch reads the publish time of the CLI's newest
  release from the npm registry. A release younger than the cooldown holds
  the updater back, and the CLI keeps the build it has.
- The npm package is the record even for native and Homebrew installs,
  because those builds carry the same version numbers.
- A CLI whose release dates horch cannot read is held back too: an age that
  cannot be checked does not pass. Antigravity and Prime publish no npm
  package, and horch knows no public record of their release dates.
- The updater gets the cooldown of each package manager that reads one
  from the environment (npm, pnpm, yarn, uv, pip), so a dependency it
  installs is as old as the CLI. Each value replaces the operator's value
  for the updater only. For npm it is a `before` date, which works in every
  npm version and wins over `min-release-age`.
- bun reads its cooldown only from `bunfig.toml` or a flag, and Homebrew
  and the native installers have none, so their dependencies get no
  cutoff.
