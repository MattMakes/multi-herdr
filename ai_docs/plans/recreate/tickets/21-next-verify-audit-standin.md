# 21: next shows verify and fix steps, the audit log is used, and a writer can test an http unit

<!-- horch-ticket: 1 -->
**Persona:** primary `opus-hardening`, fallback `opus` · **Parallel:** yes
**Kind:** fix
**Review:** light
**Check:** `python3 -m unittest discover -s tests/skills/app-recreate -p 'test_*.py' && python3 -m unittest discover -s scripts/skill-intake/tests -p 'test_repo_rules.py' && python3 scripts/comments/comment_lint.py check && python3 scripts/deadcode/dead_lint.py check`
**Skills:** `tdd`
**Own:** `skills/skill-intake/scripts/intakelib/recreate/cmd_next.py`, `tests/skills/app-recreate/test_next_verify_audit.py`

Spec: `docs/specs/recreate.md` (parallel roles, GATE 2 and the fix loop, stand-in backend, security).

## Goal

The controller can run a whole task from `recreate next` only, the findings of the auditor reach the operator, and a writer can test a unit that needs a backend.

## Context

3 facts from the T-16 worker, each one true in the landed code:
1. `recreate next` never lists `verify` or a fix run. A controller that follows `next` never reaches GATE 2.
2. No command reads `C/sweep/audit.jsonl` of the auditor.
3. A writer or a reviewer gets no stand-in server for an http unit. Only `verify` starts 1.

## Steps

1. Write failing tests in `test_next_verify_audit.py` for each fact.
2. `next`: after the reviewer of a unit passes, `next` lists `verify` for that unit. After a failed verify with fix entries, it lists the fix run for the writer, up to the limit of the fix loop. After the last unit, it lists `report` and then `export`. It marks each step that the operator must run.
3. Audit log: `triage` or the GATE 1 packet step reads the audit log. Each entry of the auditor shows in the GATE 1 packet with its file role. A malformed log stops the command with a clear message.
4. Stand-in server for a writer: add a way that a clean role can start the stand-in backend of its own unit on a loopback port, with data that is already on the clean side only. It must not give the role a read of `C`. If that is not possible with the clean-side data, do not build it: write the reason and the options in your report.

## Constraints

- No third-party library. No code comments. Plain ASCII in test files.
- Find the files in the landed code. If the change needs a file that another task in work owns, send a QUESTION line.
- When your change alters what a command does, update its lines in `skills/app-recreate/SKILL.md` and the role files, after T-16 is on `fleet/recreate`.
- Do not drop your worktree before the finish step. If `test_roles` fails with a timeout in the land step, run finish again 1 time.
- Complexity: read the section Complexity thresholds of `/Users/mascott/projects/v1/multi-herdr/ai_docs/plans/recreate/early-start.md`.

## Report

Send the summary with `horch ledger done`.
