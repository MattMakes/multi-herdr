# 30: Triage and fix issues #448, #449, #450, #451 (hark-fit-and-specs)

<!-- horch-ticket: 1 -->
**Persona:** primary `opus` · **Parallel:** yes
**Kind:** quality
**Review:** none
**Check:** `python3 scripts/comments/comment_lint.py check`
**Own:** `skills/hark/engine/tests/fit_pipeline/`, `docs/specs/hark/listen-find.md`, `docs/specs/hark/recipes-impacts.md`, `docs/reports/issue-triage/30-hark-fit-and-specs.md`
**Do not touch:** `CHANGELOG.md`, `docs/tickets/`

## Goal

Each issue below has 1 verdict with evidence in `docs/reports/issue-triage/30-hark-fit-and-specs.md`, and each valid issue that is in scope is fixed with a test.

## Issues

- #448: skills/hark/engine/tests/fit_pipeline/conftest.py: the S5 fixture places S1 at 100 ms, not the 200 ms `fit.md` specifies
- #449: skills/hark/engine/tests/fit_pipeline/test_engine.py: `test_a_13_auto_chooses_by_character` accepts a gesture the spec does not
- #450: docs/specs/hark/listen-find.md: the F3 example says 1 window for a 3 s span; the formula gives 5
- #451: docs/specs/hark/recipes-impacts.md: the mallet gate prints 0.39018 s; its formula gives 0.40018 s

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
3. Decide the verdict. Write it in `docs/reports/issue-triage/30-hark-fit-and-specs.md` at once, with the evidence (`file:line`, commit id, or command output).
4. For each issue you fix: write or change a test that fails without the fix. Then make the fix. Check: the test passes.
5. Remove each `#[allow(...)]`, constant, import or helper that your fix made unused. Do not remove other dead code; name it in the report.
6. Run the Check of this ticket. Check: exit code 0.
7. Run `horch ledger complexity`. Fix each finding in the functions you changed.
8. Commit. Put `Fixes #<number>` in the commit message for each `VALID-FIXED` issue only.

## Report file

`docs/reports/issue-triage/30-hark-fit-and-specs.md` has 1 section per issue: `## #<number> <verdict>`, then `Evidence:`, `Change:` (files and the test name, or `none`), and for `VALID-DEFERRED` a `Proposed fix:` with its size and its risk. End the file with `## Outside my scope`: each other defect or dead code you saw, with `file:line`.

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

- `docs/reports/issue-triage/30-hark-fit-and-specs.md` has 1 verdict with evidence for each of the 4 issues.
- Each `VALID-FIXED` issue has a test that fails without the fix.
- The Check exits 0 and `horch ledger finish` passes every step.

## Report

Run `horch ledger done` with 1 line per issue: `#<number> <verdict>`, then the files you changed outside **Own**, then each gotcha.
