# Changelog fragments

Each operator-visible change adds 1 file here: `changelog.d/<kebab-slug>.md`. Parallel tasks then add separate files and never conflict on `CHANGELOG.md`.

## Format

- The file name matches `^[a-z0-9][a-z0-9-]*\.md$`. This `README.md` is the only exception. Subdirectories are not allowed.
- The file is UTF-8 text, has at least 1 non-empty line and ends in a newline.
- Each entry starts with `- `. Its continuation lines start with 2 spaces.
- The file has no Markdown heading: no line starts with `#`.

```markdown
- `horch example` prints the example of a command. A long entry goes on
  with an indent of 2 spaces.
```

## Release

Never edit `## Unreleased` in `CHANGELOG.md`. At release, `scripts/release-prepare.sh` validates the fragments, joins them in file name order under the new version in `CHANGELOG.md`, and removes them.

A merge to `main` with at least 1 fragment publishes a release. A change that the operator cannot see adds no fragment.

Check the fragments with `scripts/check-changelog-fragments.sh`. The gate and CI run it too.
