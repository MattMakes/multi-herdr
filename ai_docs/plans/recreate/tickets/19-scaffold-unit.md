# 19: A writer role can write the shared clean scaffold in K/out

<!-- horch-ticket: 1 -->
**Persona:** primary `opus-hardening`, fallback `opus` · **Parallel:** yes
**Kind:** fix
**Review:** light
**Check:** `python3 -m unittest discover -s tests/skills/app-recreate -p 'test_*.py' && python3 -m unittest discover -s scripts/skill-intake/tests -p 'test_repo_rules.py' && python3 scripts/comments/comment_lint.py check && python3 scripts/deadcode/dead_lint.py check`
**Skills:** `tdd`, `security-review`
**Own:** `skills/skill-intake/scripts/intakelib/recreate/app_domain.py`, `tests/skills/app-recreate/test_scaffold_unit.py`
**Do not touch:** `skills/app-recreate/SKILL.md`, `skills/app-recreate/roles/`, `tests/skills/app-recreate/test_e2e_pipeline.py`

Spec: `docs/specs/recreate.md` (per-unit clean-room wall, parallel roles, shared clean-side contract).

## Goal

The pipeline has 1 defined owner for the shared clean scaffold `K/out/`, and no step needs a write that the domain rules forbid.

## Context

- The verify record of a unit can list files under `out/`, the shared clean scaffold in `K/out/` (for example the project manifest and the entry file of the internal app). The export of T-15 copies them.
- The T-15 worker found: no role has `K/out` in its write set. Its end-to-end test writes the scaffold as a controller step.
- The clean units are in `K/units/<U>/out/`. A clean role never reads `C`.

## Decision (orchestrator)

The scaffold is 1 reserved unit with the ID `scaffold`. It is in wave 0, before each capability unit. A writer role with this unit has `K/out/` in its write set and nothing else outside its own unit folder. A reviewer role reviews it like each other unit. GATE 2 verifies it. Each capability unit depends on it. Each capability writer can read `K/out/` and cannot write it.

## Steps

1. Read how the landed code makes units, write sets, briefs, `status` and `next`. If the change needs a file that is not in Own, send a QUESTION line with the file and the reason, then continue with the files in Own.
2. Write failing tests in `test_scaffold_unit.py`: the scaffold unit exists after GATE 1 approval; its writer can write `K/out/`; a capability writer that writes `K/out/` makes a domain incident; `recreate next` offers the scaffold unit first; a capability unit is blocked when the scaffold unit failed.
3. Make the tests pass.

## Constraints

- No third-party library. No code comments.
- Do not change the format of `verify.json`.
- Do not drop your worktree before the finish step. If `test_roles` fails with a timeout in the land step, run finish again 1 time.
- Complexity: read the section Complexity thresholds of `/Users/mascott/projects/v1/multi-herdr/ai_docs/plans/recreate/early-start.md`.

## Done when

The Check passes with the tests of step 2.

## Report

Send the summary with `horch ledger done`. Name each file outside Own that you changed.
