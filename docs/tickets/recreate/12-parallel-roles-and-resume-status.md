# 12: Parallel per-unit role orchestration, scoped domain snapshots, and `recreate status` / `recreate next`

<!-- horch-ticket: 1 -->
**Persona:** primary `opus-hardening`, fallback `opus` · **Parallel:** yes
**Kind:** security
**Review:** full
**Check:** `python3 -m unittest discover -s tests/skills/app-recreate -p 'test_parallel_roles.py' && python3 -m unittest discover -s scripts/skill-intake/tests && python3 scripts/comments/comment_lint.py check && python3 scripts/deadcode/dead_lint.py check`
**Skills:** `tdd`, `security-review`, `skill-intake`
**Own:** `skills/skill-intake/scripts/intakelib/recreate/app_domain.py`, `skills/skill-intake/scripts/intakelib/recreate/app_roles.py`, `skills/skill-intake/scripts/intakelib/recreate/cmd_brief.py`, `skills/skill-intake/scripts/intakelib/recreate/cmd_spawn.py`, `skills/skill-intake/scripts/intakelib/recreate/cmd_role_result.py`, `skills/skill-intake/scripts/intakelib/recreate/cmd_status.py`, `skills/app-recreate/schemas/unit-report.schema.json`, `tests/skills/app-recreate/test_parallel_roles.py`
**Do not touch:** `skills/skill-intake/scripts/intakelib/roles.py`, `skills/skill-intake/scripts/intakelib/domain.py`, `skills/app-recreate/scripts/recreate.py`, `scripts/skill-intake/tests/`

Spec: `docs/specs/recreate.md` (Implementation Decision 8: Unit-scoped artifacts and concurrency; User Stories 36, 41–42).

## Goal

Enable concurrent per-unit and per-observer-run clean-room role orchestration (`recreate brief`, `recreate spawn`, `recreate role-result`) with scoped per-unit domain snapshot checks, source-blind clean briefs, per-unit writer/reviewer reports, and a deterministic `recreate status` / `recreate next` command for multi-session resume.

## Requirements

- **Clean-room and supply-chain constraints**: This is a clean-room rewrite. Never read `/Users/mascott/projects/rea` or `/Users/mascott/projects/v1/multi-herdr/ai_docs/research/rea/`. Standard-library Python 3.11+ only, zero third-party tools, zero code comments (ADR 0004), zero use of the prohibited API key environment variable (ADR 0008), plain printable ASCII only under `skills/skill-intake/`. Leave `skill-intake`'s `roles.py` and `domain.py` untouched.
- **Parallel role orchestration (`app_roles.py`, `cmd_brief.py`, `cmd_spawn.py`, `cmd_role_result.py`, `unit-report.schema.json`)**:
  - Support all 6 clean-room roles: `observer`, `auditor`, `analyst`, `sanitizer`, `writer`, and `reviewer`, storing per-unit artifacts under `C/units/<unit>/`, `D/drafts/<unit>/`, and `K/units/<unit>/` (unit brief, writer report `K/units/<unit>/report.json`, reviewer report `K/units/<unit>/review.json`, status files) and per-run observer artifacts under `C/runs/<run-id>/`.
  - Allow multiple role workers to be active simultaneously on distinct units or distinct observer runs while rejecting duplicate concurrent claims on the same `(role, unit)` or `(observer, run_id)`.
  - Render briefs from fixed templates taking no free text (only task paths, controller role name, and validated plain `--unit` / `--run-id` / `--fix` flags); align the `observer` brief with Ticket 05's proven direct vs controller-brokered sandbox execution mode.
  - Validate every clean-side brief (`writer`, `reviewer`) with `app_scan.scan_clean_text` so clean briefs name ONLY `K` paths and never leak source identifiers, shingles, or `C`/`D` paths (exiting 9 without writing on leak).
  - Spawn via `horch spawn intake-<role> --exact ...` (honoring `APP_RECREATE_HORCH` / `SKILL_INTAKE_HORCH` test seam) and record append-only `start` / `end` / `abort` lines in `C/roles.jsonl`.
- **Scoped per-unit domain snapshots (`app_domain.py`)**:
  - Take per-worker before/after snapshots verifying each worker only modified its own scoped write set (plus shared controller metadata and concurrent sibling units' own scoped paths when running in parallel).
  - Raise a **unit-scoped incident** (`C/units/<unit>/incidents/`) when a worker writes outside its own unit's write set on its own side, and raise a **task-level incident** (`C/contaminated/incidents/`) on any cross-side write.
- **Deterministic resume state (`cmd_status.py`)**:
  - Implement `recreate status --task <T>` and `recreate next --task <T>` reading on-disk GATE 1 decisions, unit dependency waves, active workers in `C/roles.jsonl`, handoff manifests, contract presence, and unit verdicts, printing deterministic JSON of unit states and the exact next runnable actions (respecting wave order and shared-contract prerequisite before wave 1 writers).

## Steps

1. Write failing CLI tests in `tests/skills/app-recreate/test_parallel_roles.py` (with a fake `horch` executable test seam) covering: 2 concurrent `analyst` or `writer` workers on distinct units succeeding simultaneously, duplicate concurrent spawn on the same `(role, unit)` refused, clean brief leakage check exiting 9 without writing, unit-scoped out-of-set write creating a unit incident without tainting unrelated units, cross-side write creating a task-level incident, and `recreate status` / `recreate next` returning exact wave-ordered next actions across restarts.
2. Add `skills/app-recreate/schemas/unit-report.schema.json`.
3. Implement `app_domain.py`, `app_roles.py`, `cmd_brief.py`, `cmd_spawn.py`, `cmd_role_result.py`, and `cmd_status.py`.
4. Run the Check command and confirm all tests, `scripts/skill-intake/tests`, comment lint, and dead-code lint pass.

## Done when

The Check passes, concurrent workers on distinct units run and settle cleanly with scoped domain snapshot enforcement, cross-side writes trigger task-level incidents, clean briefs never leak, and `recreate status` / `recreate next` deterministically resumes multi-wave runs from disk.
