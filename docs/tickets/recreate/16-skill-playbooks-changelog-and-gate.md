# 16: Complete `app-recreate` skill playbooks, references, repo-rules tests, `CHANGELOG.md`, and whole-feature verification

<!-- horch-ticket: 1 -->
**Persona:** primary `sonnet-feature`, fallback `opus` · **Parallel:** yes
**Kind:** docs
**Review:** light
**Check:** `scripts/script-tests.sh && cargo test -p horch-core --test all skills_catalog:: && cargo test -p horch-core --test all intake_roster:: && just teammates-check && python3 scripts/comments/comment_lint.py check && python3 scripts/deadcode/dead_lint.py check`
**Skills:** `document`, `skill-intake`
**Own:** `skills/app-recreate/SKILL.md`, `skills/app-recreate/roles/`, `skills/app-recreate/references/`, `tests/skills/app-recreate/test_repo_rules.py`, `CHANGELOG.md`
**Do not touch:** `skills/skill-intake/`, `teammates/`, `crates/`, `scripts/skill-intake/tests/`

Spec: `docs/specs/recreate.md` (Implementation Decision 1; Testing Decisions; Further Notes: Supporting repo updates).

## Goal

Finalize the `app-recreate` bundled skill documentation (`SKILL.md`, all 6 role playbooks, and reference pages naming exact implemented CLI commands and schemas), add repository-hygiene tests mirroring `skill-intake`'s `test_repo_rules.py`, record the user-visible change in `CHANGELOG.md`, and verify the complete suite passes all repository gates.

## Requirements

- **Clean-room and supply-chain constraints**: This is a clean-room rewrite. Never read `/Users/mascott/projects/rea` or `/Users/mascott/projects/v1/multi-herdr/ai_docs/research/rea/`. Zero code comments in Python tests (ADR 0004), zero use of the prohibited API key environment variable (ADR 0008), zero bytecode in `skills/` (ADR 0169).
- **Complete `skills/app-recreate/SKILL.md` (<= 12 KB, total skill dir <= 160 KB)**:
  - Document the full 6-stage `app-recreate` workflow with exact implemented `recreate` subcommands, flags, exit codes, GATE 1 pause contract, parallel wave dispatch, per-unit GATE 2 fix loop and failure isolation, destination export (including static-sandbox command printout), and `recreate compare` incremental evolution.
  - Explicitly name every reference file under `skills/app-recreate/references/` so `skills_own_reference_files_are_named_in_their_skill` in `skills_catalog.rs` passes.
  - Use the domain glossary terms from `GLOSSARY.md` (`outside app`, `internal app`, `capability`, `capability list`, `capability comparison`, `observer`, `scenario`, `stand-in backend`, `unit`, `operator`).
- **Role playbooks (`skills/app-recreate/roles/`)**: Write concise, actionable playbooks for all 6 clean-room roles: `observer.md`, `auditor.md`, `analyst.md`, `sanitizer.md`, `writer.md`, and `reviewer.md` matching the exact brief paths, schemas, and status-file contracts implemented in Tickets 05, 09, 10, 12, and 14.
- **Reference docs (`skills/app-recreate/references/`)**: Write `process.md` (6-stage pipeline and CLI reference), `threat-model.md` (three-side trust walls, sandboxed runner, nested macOS sandbox behavior from Ticket 05, and Chrome CDP isolation), `web-observation.md` (1-tab-per-worker Chrome capture, source maps, HAR import, stand-in backend), and `export-and-compare.md` (standalone internal git repo export, asset checklist, capability comparison).
- **Repository hygiene test (`tests/skills/app-recreate/test_repo_rules.py`)**: Verify zero occurrences of the prohibited API key environment variable name, plain printable ASCII in `skills/app-recreate/scripts/` and `tests/skills/app-recreate/`, zero `.pyc`/`__pycache__` files under `skills/app-recreate/`, and zero licence/notice files inside `skills/app-recreate/`.
- **`CHANGELOG.md`**: Add a concise user-visible entry describing `app-recreate`, `app-recreator`, `intake-observer`, sandboxed observation, own Chrome CDP client, stand-in backend, multi-layer copied-text gate, standalone internal git repo export, and `recreate compare`.

## Steps

1. Inspect the implemented `recreate` subcommands in `skills/skill-intake/scripts/intakelib/recreate/cmd_*.py` and schemas in `skills/app-recreate/schemas/` so every documented command, flag, and artifact path is exact.
2. Write `skills/app-recreate/roles/{observer,auditor,analyst,sanitizer,writer,reviewer}.md` and `skills/app-recreate/references/{process,threat-model,web-observation,export-and-compare}.md`.
3. Update `skills/app-recreate/SKILL.md` (confirming <= 12 KB and total `skills/app-recreate/` <= 160 KB, naming every reference file).
4. Add `tests/skills/app-recreate/test_repo_rules.py` and the `CHANGELOG.md` entry.
5. Run the Check command and verify every script suite (including `scripts/skill-intake/tests` and all `tests/skills/app-recreate`), Rust catalog/roster tests, `just teammates-check`, comment lint, and dead-code lint are green.

## Done when

The Check passes, `skills/app-recreate/` stays within the bundled size budget with every reference named, all 6 role playbooks match the implemented CLI, `CHANGELOG.md` is updated, and all repository checks pass.
