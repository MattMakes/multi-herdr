# 32: Triage and fix issues #454, #455, #456, #457 (pw-scripts)

<!-- horch-ticket: 1 -->
**Persona:** primary `opus` · **Parallel:** yes
**Kind:** quality
**Review:** none
**Check:** `python3 scripts/comments/comment_lint.py check`
**Own:** `skills/incremental-game-design/scripts/pw_players.py`, `skills/incremental-game-design/scripts/pw_rebalance.py`, `skills/incremental-game-design/scripts/pw_timing.py`, `skills/incremental-game-design/scripts/pw_proof.py`, `skills/incremental-game-design/scripts/pw_sheets.py`, `docs/reports/issue-triage/32-pw-scripts.md`
**Do not touch:** `CHANGELOG.md`, `docs/tickets/`

## Goal

Each issue below has 1 verdict with evidence in `docs/reports/issue-triage/32-pw-scripts.md`, and each valid issue that is in scope is fixed with a test.

## Issues

- #454: skills/incremental-game-design/scripts: `pw_players`, `pw_rebalance` and `pw_timing` hand-copy constants of `pw_design` and `pw_proof`
- #455: skills/incremental-game-design/scripts/pw_proof.py: `idle_terms` swallows `OverflowError` and leaves `kappa` unset
- #456: skills/incremental-game-design/scripts/pw_sheets.py: `dash_indicators` hard-codes the cells C13 and C14 and asserts the list order
- #457: skills/incremental-game-design/scripts/pw_timing.py: the content repair is disabled by `REPAIR_ROUNDS = 0` but its loop is kept

## Context

The repository has 99 open GitHub issues. Most came from a comment sweep at commit `877421c`: each issue records 1 hack that a deleted comment excused. Some are already fixed. Some no longer apply. Some are not worth a fix. 34 other workers triage the other issues at the same time, each in its own files. The line numbers in an issue are those of commit `877421c`; the code moved since then.

## Verdicts

Give each issue exactly 1 verdict:

- `SOLVED`: the code on the run branch no longer has the defect. Give the `file:line` that proves it.
- `NOT-APPLICABLE`: the code or the feature that the issue names is gone. Give the evidence.
- `INVALID`: the issue describes no real defect, or its fix costs more than it gives. Give the reason.
- `VALID-FIXED`: the defect is real and you fixed it in this ticket.
- `VALID-DEFERRED`: the defect is real, but the fix is out of scope (see below). Describe the fix and its size.

## Scope of a fix

Fix an issue only when all of these are true:

- The fix is local: about 150 changed lines or fewer, tests included.
- The fix does not change the architecture, a public CLI contract, a file format or a database schema.
- The fix does not remove support for data that an older horch release wrote, unless the issue body or the code states a removal condition and that condition is true today. Prove it with `git log` or `git tag --contains`.
- The fix does not need a network lookup of a fact you cannot verify (for example a vendor price).

Otherwise give `VALID-DEFERRED`. The operator said: do not overhaul the architecture; make legitimate improvements.

## Steps

1. For each issue, run `gh issue view <number>`. Read the whole body.
2. Find the code the issue names on the run branch. Use the symbol names, not the line numbers. Check: `grep -rn "<symbol>" crates scripts skills` finds it, or proves it is gone.
3. Decide the verdict. Write it in `docs/reports/issue-triage/32-pw-scripts.md` at once, with the evidence (`file:line`, commit id, or command output).
4. For each issue you fix: write or change a test that fails without the fix. Then make the fix. Check: the test passes.
5. Remove each `#[allow(...)]`, constant, import or helper that your fix made unused. Do not remove other dead code; name it in the report.
6. Run the Check of this ticket. Check: exit code 0.
7. Run `horch ledger complexity`. Fix each finding in the functions you changed.
8. Commit. Put `Fixes #<number>` in the commit message for each `VALID-FIXED` issue only.

## Report file

`docs/reports/issue-triage/32-pw-scripts.md` has 1 section per issue: `## #<number> <verdict>`, then `Evidence:`, `Change:` (files and the test name, or `none`), and for `VALID-DEFERRED` a `Proposed fix:` with its size and its risk. End the file with `## Outside my scope`: each other defect or dead code you saw, with `file:line`.

## Constraints

- Edit the files in **Own**. A fix that removes a duplicate can need a small edit in another file: make only that edit, and list the file in the report. If the fix needs more than 20 lines outside **Own**, give `VALID-DEFERRED`.
- Do not comment on, label, close or edit any GitHub issue or pull request. The orchestrator does that with the operator.
- Do not edit `CHANGELOG.md`.
- Do not add code comments: the comment lint refuses them (`docs/adr/0004-no-comments-in-code.md`).
- Do not clear a warning with a new `#[allow]`, a raised threshold, or a skipped or deleted test.
- Do not accept a flaky test. If a test fails once and passes on a second run, find the cause or report it as `BLOCKED:`.
- Never read, set or use `ANTHROPIC_API_KEY`.
- If the land step reports a conflict, rebase on the run branch and keep both changes. Ask with `horch tell orchestrator "QUESTION: ..."` and end your turn only when the 2 changes cannot both stay.
- This unit has no Rust check. Find the tests of the files you change (see `docs/testing-and-gates.md` and the `tests/` folder next to the script). Run them before and after your change. Write the exact command and its result in the report.

## Done when

- `docs/reports/issue-triage/32-pw-scripts.md` has 1 verdict with evidence for each of the 4 issues.
- Each `VALID-FIXED` issue has a test that fails without the fix.
- The Check exits 0 and `horch ledger finish` passes every step.

## Report

Run `horch ledger done` with 1 line per issue: `#<number> <verdict>`, then the files you changed outside **Own**, then each gotcha.
