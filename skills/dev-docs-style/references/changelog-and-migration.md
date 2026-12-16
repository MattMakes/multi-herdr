# Changelogs, breaking changes and migration guides

Rules N1 to N6 in `rule-catalog.md`.

## Changelog layout (N1, N2)

Use the Keep a Changelog layout:

- `## [Unreleased]` sits at the top.
- Released versions follow, the most recent first, as
  `## [MAJOR.MINOR.PATCH] - YYYY-MM-DD`.
- Inside a version, categories appear in this sequence, and an empty one is
  dropped: `Added`, then `Changed`, then `Deprecated` and `Removed`, then `Fixed`, ending with `Security`.
- Compare links for each version sit at the bottom of the file.

## Entry content (N3)

Each entry:

1. Names the changed thing in code font.
2. Says what it means for the reader.
3. Says what the reader must do, if anything.
4. Closes with a link to the issue or pull request.

Rewrite commit messages. Never paste them. Leave out work that a user cannot
see: dependency bumps with no visible effect, refactors, test or CI changes.

### Worked example: from commit messages

Before (fictional):

```markdown
## 2.3.0

- chore(deps): bump yaml-lib to 6.0.1
- feat: xlsx export
- fix crash on empty dir
```

After:

```markdown
## [2.3.0] - 2026-11-02

### Added

- `export --format xlsx` writes the report as a spreadsheet. To use it, add
  `--format xlsx` to your export command. ([#212](https://example.com/issues/212))

### Fixed

- `scan` no longer stops with an error when a folder is empty. No action is
  needed. ([#208](https://example.com/issues/208))

[2.3.0]: https://example.com/compare/v2.2.0...v2.3.0
```

The dependency bump is gone because a user sees no change from it.
TODO(verify): the release date and the issue numbers, when the user did not
supply them.

## Breaking changes (N4)

A change breaks existing users when callers get a different result, even if
no signature, flag or field changed. Treat it as breaking.

- Put breaking entries first inside their version.
- Mark them the same way every time, inside the standard categories, for
  example a leading **BREAKING:**.
- Give the action that restores the old behavior, or link to the migration
  guide.

### Worked example: silent behavior change

Before:

```markdown
### Changed
- list output now sorted by size
```

After:

```markdown
### Changed

- **BREAKING:** `list_files()` returns files sorted by size, largest first.
  The signature is the same. To keep the old order by name, sort the result
  by name in your code: `sorted(list_files(path), key=name_of)`. See
  [Migrate to 3.0](https://example.com/docs/migrate-3.0).
  ([#301](https://example.com/pull/301))
```

This entry goes first in its version.

## Deprecations (N5)

A deprecation entry gives the replacement, the version or date that removes
the old element, and how the two differ. The changelog, the API reference
(rule A6) and each warning printed at run time have to agree on one successor and one
version. If they disagree, report a High finding and ask the orchestrator
which is right.

## Upgrade path for a breaking release (N6)

Write this page as steps the reader carries out. Give it these sections, in order:

1. Title that names the old and the new version or API: "Migrate from 2.x to 3.0".
2. Intro: who should follow it, and about how long it takes.
3. Prerequisites: the versions involved, a known way to return the code (a
   committed clean working tree), and, when the upgrade rewrites stored data,
   a backup of that data with a tested restore step.
4. Numbered steps. Each step shows the code before and after the edit.
5. Verification: a check the reader runs, and its expected output.
6. Rollback: the rollback method and the data restoration plan. When the
   upgrade cannot be undone, say so in the intro and here: mark it
   irreversible.
7. Next steps: links to related pages.

Every install, check and rollback line below is text for the reader. Never
run it. Use placeholders, not a real package or a real package runner.

### Example skeleton

````markdown
# Migrate from PACKAGE_NAME 2.x to 3.0

This guide is for developers who call `list_files()` in PACKAGE_NAME 2.x.
It takes about 20 minutes.

## Prerequisites

- PACKAGE_NAME 2.x installed.
- A clean working tree with your work committed, so that you can return to it.
- A backup of the data that 3.0 rewrites, and a restore of it that you have
  tested. TODO(verify): which stored data 3.0 changes.

## Upgrade the package

1. To upgrade, run your package manager's install command for the new
   version:

   ```sh
   PACKAGE_MANAGER install PACKAGE_NAME==TARGET_VERSION
   ```

   - `PACKAGE_MANAGER`: the tool that installs your dependencies.
   - `PACKAGE_NAME`: the name of the package.
   - `TARGET_VERSION`: the version to move to, for example 3.0.0.

## Update the call sites

2. Sort the result by name where your code needs the old order.

   Before:

   ```python
   files = list_files(path)
   ```

   After:

   ```python
   files = sorted(list_files(path), key=name_of)
   ```

## Verify the migration

3. Run your project's checker to find calls that still use old API names:

   ```sh
   CHECKER_COMMAND --find OLD_API_NAME
   ```

   - `CHECKER_COMMAND`: the command that runs your project's checks.
   - `OLD_API_NAME`: the name of the deprecated call.

   Expected output:

   ```text
   0 matches for OLD_API_NAME
   ```

## Roll back

Version 2.x cannot read data that 3.0 rewrote, and that data does not
convert back. Without the data backup from the prerequisites, this upgrade is
irreversible.

To return to 2.x, restore the data backup with your tested restore step,
then reinstall the earlier version and undo the commit that edited the call
sites:

```sh
PACKAGE_MANAGER install PACKAGE_NAME==PREVIOUS_VERSION
git revert CALL_SITE_COMMIT
```

- `PREVIOUS_VERSION`: the 2.x version you used before.
- `CALL_SITE_COMMIT`: the commit with your call-site edits.

## Next steps

- See the API reference for `list_files()`.
````
