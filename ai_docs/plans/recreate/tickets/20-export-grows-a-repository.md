# 20: A second export adds to the internal repository and keeps the earlier capabilities

<!-- horch-ticket: 1 -->
**Persona:** primary `backend-developer`, fallback `opus` · **Parallel:** yes
**Kind:** fix
**Review:** light
**Check:** `python3 -m unittest discover -s tests/skills/app-recreate -p 'test_*.py' && python3 -m unittest discover -s scripts/skill-intake/tests -p 'test_repo_rules.py' && python3 scripts/comments/comment_lint.py check && python3 scripts/deadcode/dead_lint.py check`
**Skills:** `tdd`
**Own:** `tests/skills/app-recreate/test_export_incremental.py`

Spec: `docs/specs/recreate.md` (export to the internal repository; capability comparison).

## Goal

An operator runs a second recreate task with more capabilities and exports to the same internal repository. The repository then holds the earlier capabilities and the new ones.

## Context

- The operator's aim: the internal app grows when the outside project grows. The comparison command shows what is new, and a later task builds only that.
- Fact from the T-16 worker: `recreate export` onto a repository that has commits removes all tracked files on the new branch. A second task drops the earlier capabilities.

## Steps

1. Write failing tests in `test_export_incremental.py`: export task A with units 1 and 2; export task B with unit 3 to the same destination. Then: the files of units 1, 2 and 3 are present; the internal capability list holds all 3; a file of unit 1 that task B also writes is replaced only when task B verified it; a file that a person changed after export A is not overwritten in silence, and the command stops and names it.
2. Make the export additive: it keeps a record in the destination of each exported file with its hash and its unit. It removes a file only when its unit is exported again without it.
3. Each export is 1 commit on a new branch. It never rewrites history, and it never pushes.

## Constraints

- No third-party library. No code comments. Plain ASCII in test files.
- Find the files in the landed code. If the change needs a file that another task in work owns, send a QUESTION line.
- When your change alters what a command does, update its lines in `skills/app-recreate/SKILL.md` and the role files, after T-16 is on `fleet/recreate`.
- Do not drop your worktree before the finish step. If `test_roles` fails with a timeout in the land step, run finish again 1 time.
- Complexity: read the section Complexity thresholds of `/Users/mascott/projects/v1/multi-herdr/ai_docs/plans/recreate/early-start.md`.

## Report

Send the summary with `horch ledger done`.
