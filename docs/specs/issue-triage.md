# Issue triage

The operator asked for a check of all 99 open GitHub issues: is each one valid, already solved, or no longer applicable. Valid issues with a local fix are fixed. The architecture does not change.

The tickets in `docs/tickets/issue-triage/` split the issues into 35 units by file ownership. Each unit writes 1 report in `docs/reports/issue-triage/`.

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

## GitHub

Workers do not write to GitHub. After the run, the orchestrator proposes the issue closures to the operator.
