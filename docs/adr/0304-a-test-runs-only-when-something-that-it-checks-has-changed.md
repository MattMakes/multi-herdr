# A test runs only when something that it checks has changed

The complete gate took 57 minutes on a busy Mac on 2026-12-30, and each task
ran it, also for a change that most of its suites do not read.
`scripts/affected.py` now compares the change with its base and chooses the
suites. `scripts/phase-gate.sh` and `.github/workflows/ci.yml` both read that
choice, so the gate and CI decide the same way. A changed crate brings each
crate that uses it. A file that a test reads brings that test. The script finds
these links in the sources (`cargo metadata`, `include_str!`, `#[path]` and the
paths in string literals), so no list of them can go out of date.

A push to `main` runs the complete set, because a release follows it
([ADR 0254](0254-a-release-starts-only-after-ci-passes-on-the-tip-of-main.md)).
There is 1 exception: the pull request ran every suite on an equal tree, and
all of them passed. The CI job `Every suite passed on the tree <tree>` is the
proof. A pull request that ran a part of the suites gives no such proof.

## Consequences

- **Every doubt runs everything**: a file that no rule knows, a base that git
  cannot read, `Cargo.lock`, the toolchain, `ci.yml`, `phase-gate.sh` or
  `affected.py`. The output gives the reason for each suite.
- **A path that a test builds from parts is not found.** Write it as 1 literal,
  so that a change of the file starts the test.
- **A change of the telemetry page does not run every end-to-end test.** It
  runs the ones that name telemetry. A break in another one shows on `main`,
  before a release. The text of `teammates/`, `skills/`, `workflows/` and the
  review page runs them all. A narrower rule for skills and workflows saved only
  7 % of their time, because 1 test that walks each workflow takes most of it.
- **Most pull requests save little.** They change `horch-core`, which every
  end-to-end test uses. In a replay, the 60 newest pull requests kept 87 % of
  the time of the Rust tests, and 60 single tasks kept 68 %. These numbers leave
  out the tests that the choice names one by one.
- The replay of 24 red CI runs missed none of their 47 failed jobs. 21 of these
  runs choose everything, so this is weak proof of the narrower rules.
- A push that runs no suite saves no build cache. The next pull request restores
  the cache of an earlier push.
- `just gate --all` runs every suite, for example before a large combined
  landing.
