# 35: Report the status of design issue #349

<!-- horch-ticket: 1 -->
**Persona:** primary `opus` · **Parallel:** yes
**Kind:** report
**Review:** none
**Check:** none
**Own:** `docs/reports/issue-triage/35-design-issue-349.md`
**Do not touch:** `crates/`, `scripts/`, `skills/`, `CHANGELOG.md`

## Goal

The file `docs/reports/issue-triage/35-design-issue-349.md` says which parts of GitHub issue #349 are built, which are in progress and which are not started.

## Context

Issue #349 is a design proposal: "Design: deterministic idea dispatcher, leased tasks and worktrees, supervised fleetd". It is an architecture change, so this run does not implement it. Draft PR #360 (`fleet/fleetd-build`) holds work for it. The operator wants to know if the issue is still valid, already solved, or no longer applies.

## Steps

1. Run `gh issue view 349`. Read the whole body. List each proposed change as 1 line.
2. Run `gh pr view 360` and `gh pr diff 360 --name-only`. Do not check the branch out.
3. For each proposed change, search the run branch (`grep`, `git log`) and the PR file list. Decide: built on main, in PR #360, or not started. Record the evidence (`file:line`, commit id or PR file).
4. Write `docs/reports/issue-triage/35-design-issue-349.md`: 1 table row per proposed change with its state and evidence. End with 1 verdict for the issue: `SOLVED`, `NOT-APPLICABLE`, `INVALID` or `VALID-DEFERRED`, and 1 recommendation (keep open, close, or split).
5. Commit `docs/reports/issue-triage/35-design-issue-349.md` only.

## Constraints

- Do not edit code. Do not comment on, label, close or edit any GitHub issue or pull request.
- Do not edit `CHANGELOG.md`.

## Done when

`docs/reports/issue-triage/35-design-issue-349.md` exists, has 1 row per proposed change with evidence, and ends with 1 verdict and 1 recommendation.

## Report

Run `horch ledger finish`, then `horch ledger done` with: the verdict, the count of changes in each state, and the report path.
