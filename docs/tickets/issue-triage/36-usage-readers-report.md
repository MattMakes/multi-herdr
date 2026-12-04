# 36: Report on issues #405, #406, #407 (usage-readers)

<!-- horch-ticket: 1 -->
**Persona:** primary `opus` · **Parallel:** yes
**Kind:** report
**Review:** none
**Check:** none
**Own:** `docs/reports/issue-triage/16-usage-readers.md`
**Do not touch:** `crates/`, `scripts/`, `skills/`, `CHANGELOG.md`, `docs/tickets/`

## Goal

Each of the 3 issues has 1 verdict with evidence in `docs/reports/issue-triage/16-usage-readers.md`. No code changes.

## Issues

- #405: crates/horch-core/src/usage.rs: `read_claude`, `read_codex` and `read_pi` are test-only copies of the telemetry readers
- #406: pi usage field names are guessed: the readers accept both pi and Anthropic spellings
- #407: crates/horch-core/src/usage.rs: `has_transcript` repeats the harness kinds that `telemetry::readers::locate` reads

## Context

The operator wants a report on each open GitHub issue: is it valid, already solved, or no longer applicable, and is it worth a fix. The operator said: do not implement. Most issues came from a comment sweep at commit `877421c`. The line numbers in an issue are those of that commit; the code moved since then.

## Verdicts

- `SOLVED`: the code on the run branch no longer has the defect. Give the `file:line` that proves it.
- `NOT-APPLICABLE`: the code or the feature that the issue names is gone. Give the evidence.
- `INVALID`: the issue describes no real defect, or its fix costs more than it gives. Give the reason.
- `VALID`: the defect is real. Add 4 lines: `Worth fixing: yes or no`, `Value: high, medium or low`, `Effort: small, medium or large`, `Reason: 1 sentence`.

## Steps

1. For each issue, run `gh issue view <number>`. Read the whole body.
2. Find the code the issue names. Use the symbol names, not the line numbers. Check: `grep -rn "<symbol>" crates` finds it, or proves it is gone.
3. Write `docs/reports/issue-triage/16-usage-readers.md`: 1 section per issue, `## #<number> <verdict>`, then `Evidence:` with `file:line` or command output, then the 4 lines for a `VALID` issue and a `Proposed fix:` of 1 to 3 sentences.
4. Commit the report only.

## Constraints

- Do not edit code. Do not write to GitHub: no comment, label, close or edit.
- Never read, set or use `ANTHROPIC_API_KEY`.

## Done when

The report has 1 verdict with evidence for each of the 3 issues, and the commit holds only the report.

## Report

Run `horch ledger finish`, then `horch ledger done` with 1 line per issue: `#<number> <verdict>`, and `worth fixing: yes|no` for each `VALID` issue.
