# scripts

## Purpose

The repository's scripts: the gate, the checks the gate runs, the live checks that run outside the gate, and the install and release scripts.

## Ownership

- `phase-gate.sh`: the gate, run by `just gate`
- `check-deps.sh`, `check-req-coverage.sh`, `verify-telemetry-e2e.sh`: gate steps
- `comments/`: the comment lint, its baseline and its tests
- `godot/`: the checks of the `skills/godot-*` skills and their tests
- `skill-intake/tests/`: the tests of the `skill-intake` skill's tool
- `live/`: 1 live check per family (`<family>.sh`)
- `install.sh`, `install.ps1`, `release-prepare.sh`: install and release
- `herdr-fleet`, `herdr-run`, `remove-zsh-fleet-function`: the launchers that `horch install` places, and the cleanup of the old zsh function
- `dev/overlap_check.py`: a developer tool

## Local Contracts

- `phase-gate.sh` unsets every `GIT_*` variable that can aim a git call at a repository. Keep that list equal to `REPO_ENV` in `crates/horch-marketplace/src/git.rs` ([ADR 0183](../docs/adr/0183-repository-scripts-pin-the-environment-that-git-and-horch-read.md))
- A script runs unchanged on macOS and on GNU hosts. macOS has no `timeout(1)`: bound a command with `perl -e 'alarm shift; exec @ARGV'` ([ADR 0184](../docs/adr/0184-scripts-run-unchanged-on-macos-and-gnu-hosts.md))
- Never raise `comments/baseline.json` or `godot/copied-baseline.json` to pass a check. Fix the file the check names
- The gate never runs a live check. A live check prints `PASS`, `FAIL` or `SKIP` per step, and a missing tool is `SKIP`
- A live check writes only under `.worktrees/_scratch/live-<family>/`, never `/tmp`
- A harness live check sends only dummy prompts on the operator's logins ([ADR 0177](../docs/adr/0177-harness-live-checks-send-only-dummy-prompts-on-the-operators-logins.md)). It never uses `ANTHROPIC_API_KEY`

## Work Guidance

- After a live check, append the dated result table to `docs/live-checks/<family>.md` and commit it. Keep the old tables
- The "Scripts and bundled skills" section of `docs/adr/README.md` lists the decisions for these scripts (0169 to 0194)

## Verification

- `python3 -m unittest discover -s scripts/comments/tests` and `python3 scripts/comments/comment_lint.py check`
- `python3 -m unittest discover -s scripts/godot/tests`
- `python3 -m unittest discover -s scripts/skill-intake/tests`
- `HORCH_REQUIRE_GIT=1 HORCH_REQUIRE_SQLITE=1 just gate` for a change to `phase-gate.sh`

## Child KEYS Index

- None
