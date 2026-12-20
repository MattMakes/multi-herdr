# 15: Export GATE-2-passed units to a standalone internal git repository and full end-to-end pipeline verification

<!-- horch-ticket: 1 -->
**Persona:** primary `backend-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `python3 -m unittest discover -s tests/skills/app-recreate -p 'test_*.py' && python3 -m unittest discover -s scripts/skill-intake/tests && python3 scripts/comments/comment_lint.py check && python3 scripts/deadcode/dead_lint.py check`
**Skills:** `tdd`, `api-contracts`, `skill-intake`
**Own:** `skills/skill-intake/scripts/intakelib/recreate/export.py`, `skills/skill-intake/scripts/intakelib/recreate/cmd_export.py`, `skills/app-recreate/schemas/export-manifest.schema.json`, `tests/skills/app-recreate/test_e2e_pipeline.py`
**Do not touch:** `skills/skill-intake/scripts/intakelib/install.py`, `skills/skill-intake/scripts/intakelib/repo_install.py`, `skills/app-recreate/scripts/recreate.py`, `scripts/skill-intake/tests/`

Spec: `docs/specs/recreate.md` (Implementation Decision 10: Export to a standalone internal git repository; User Stories 49–52; Testing Decisions items 1–2).

## Goal

Implement `recreate export` to export only GATE-2-passed units into a standalone internal git repository outside `multi-herdr` (with SHA-256 re-verification, generated internal capability list and asset checklist, zero copied third-party assets/licences, and static-sandbox fallback printing the exact operator command), and prove the entire fixture-repository pipeline end-to-end in `test_e2e_pipeline.py`.

## Requirements

- **Clean-room and supply-chain constraints**: This is a clean-room rewrite. Never read `/Users/mascott/projects/rea` or `/Users/mascott/projects/v1/multi-herdr/ai_docs/research/rea/`. Standard-library Python 3.11+ plus `git` only, zero third-party tools, zero code comments (ADR 0004), zero use of the prohibited API key environment variable (ADR 0008), plain printable ASCII only under `skills/skill-intake/`.
- **Export safety & verification (`export.py`, `cmd_export.py`, `export-manifest.schema.json`)**:
  - Refuse export if zero units passed GATE 2 or if `destination_path` resolves inside `multi-herdr` or inside `C`/`D`/`K`.
  - Re-verify the SHA-256 of every file belonging to GATE-2-passed units (and shared clean scaffold) against `C/units/<unit>/verify.json` before writing; fail immediately on any mismatch or tampered file.
  - Reject any exported tree containing copied third-party assets or third-party licence/notice files (`LICENSE*`, `LICENCE*`, `COPYING*`, `NOTICE*`).
  - Generate the internal app's own capability list (`capabilities.json`, conforming to `capability-list.schema.json`, containing all exported passed capabilities) and the unfulfilled asset checklist (`assets-needed.json` derived from `asset-manifest.json` with zero copied asset bytes).
  - Stage the verified export in `K/export-stage/` with `export-manifest.json`.
  - **Static sandbox handling**: If `destination_path` is writable in the current pane, write the verified clean tree to `destination_path`, initialize a fresh git repository (or commit onto a clean branch if updating an existing internal git repo), create 1 clean local commit (never pushing or opening a remote PR), and report `status: "exported"`. If `destination_path` is not writable (e.g., `PermissionError` / read-only parent outside sandbox write roots), keep the verified staged tree in `K/export-stage/`, report `status: "staged-for-operator"`, and print the exact one-line `recreate export --task <T> --dest <path>` command for the operator to run.
- **Full end-to-end fixture-repository pipeline test (`test_e2e_pipeline.py`)**:
  - Drive a hand-written multi-capability fixture git repository from start to finish through the CLI seam (`python3 -I -B`): `acquire` -> `capabilities` -> `graph` -> `triage` -> `gate1` (selecting `build`, `later`, `never`, target language, destination path) -> `scan` / `handoff` / `contract` -> `brief` / `spawn` / `role-result` / `status` -> `verify` (GATE 2) -> `report` -> `export` -> `compare` (comparing outside list vs exported internal capability list).
  - Assert zero source text and zero `C`/`D` paths appear anywhere in clean-side worker inputs (`K/briefs/`, `K/handoff/`, `K/context.json`, `K/units/*/fixes.json`).
  - Assert only `build` GATE-2-passed units are exported, destination is a valid standalone git repository with 1 commit, `capabilities.json`, and `assets-needed.json`, zero copied assets or third-party licence files exist in the destination, and a non-writable destination verifies the staged export in `K` and prints the exact `recreate export --task <T> --dest <path>` command.

## Steps

1. Write failing CLI tests in `tests/skills/app-recreate/test_e2e_pipeline.py` covering the full multi-capability fixture pipeline, SHA-256 tamper refusal, destination-inside-repo refusal, zero-passed-units refusal, non-writable destination staged fallback printing exact command, updating an existing internal git repo on a clean branch, and `recreate compare` against the exported internal capability list.
2. Add `skills/app-recreate/schemas/export-manifest.schema.json`.
3. Implement `export.py` and `cmd_export.py`.
4. Run the Check command and confirm the entire `tests/skills/app-recreate/` suite, entire `scripts/skill-intake/tests/` suite, comment lint, and dead-code lint pass.

## Done when

The Check passes, `recreate export` safely exports verified GATE-2-passed units to a standalone internal git repository (or prints the exact operator command when destination is outside writable roots), and the end-to-end fixture pipeline test proves clean-room isolation from acquisition through export and capability comparison.
