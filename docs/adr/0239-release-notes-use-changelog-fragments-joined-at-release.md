# Release notes use changelog fragments that are joined at release

A task that makes an operator-visible change adds 1 file
`changelog.d/<kebab-slug>.md` with 1 release note. It does not edit
`## Unreleased` in `CHANGELOG.md`. Parallel tasks then never touch the same
file, so `CHANGELOG.md` stops being a hotspot of the run.
`scripts/check-changelog-fragments.sh` checks the fragments. `scripts/release-prepare.sh`
joins them into `CHANGELOG.md` at release and removes them.

The note moves from 1 shared file to 1 file for each change. A rule that serializes tasks that own
`CHANGELOG.md` was not chosen. It would make every user-visible task wait for
the others.

## Consequences

- Nobody edits `CHANGELOG.md` between releases. Only `release-prepare.sh`
  changes it.
- A fragment that the check rejects blocks the task that adds it, not the other
  tasks of the run.
- `changelog.d/` holds only the fragments of unreleased changes. After
  `release-prepare.sh` it is empty.
