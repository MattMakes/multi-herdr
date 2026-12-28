# The dev build settings are the ones that measured fastest

3 build settings exist because a measurement on this workspace chose them.
`[profile.dev] codegen-units = 16` in the root `Cargo.toml` cut the
incremental test build from 17 s to between 7 and 9 s: most of the old time
was kernel time that grows with the number of codegen units. `horch`,
`horch-core` and `horch-e2e` build their integration tests as 1 target,
`all`, which cut the same build to 5.7 s and the compile CPU of CI by 33 %.
CI sets `CARGO_PROFILE_DEV_DEBUG: line-tables-only`, which saves about 8 % of
its compile CPU and keeps the line numbers of a panic.

## Consequences

- `codegen-units = 4` was rejected: a build after an edit of the crate you
  work on got 60 % slower. `64` was rejected: it gave less than half the
  gain.
- `line-tables-only` is not set for local builds, because a debugger then
  cannot show local variables.
- Release `lto = true` with `codegen-units = 1` was rejected: the release
  build took 3 times as long for a binary 6 % smaller.
- `sccache` was rejected: it cannot cache incremental builds, and the CI
  cache already covers the dependencies. A faster linker was rejected: the
  link is a small share of the build, and the default linkers are fast.
- A test file that changes the process environment stays its own target.
- Change one of these settings only with a new measurement. The numbers are
  from 2026 on the operator's machine and will move with the code.
