# Early start: your task started before T-1 landed

The operator ordered a wide fan-out. The orchestrator removed the dependency of your task on T-1 (and, for T-10 and T-11, on the tasks named below). T-1 is in work in another worktree. It creates the scaffold.

## The layout that T-1 creates

- Library modules: `skills/skill-intake/scripts/intakelib/recreate/`
- Command-line entry: `skills/app-recreate/scripts/recreate.py`
- Schemas: `skills/app-recreate/schemas/`
- Tests and the test base: `tests/skills/app-recreate/` (`base.py`)

## Rules

1. Create only new files: your own modules, your own schemas and your own test files. Use the layout above.
2. Do not create and do not edit a file that T-1 owns: `recreate.py`, `base.py`, the package `__init__.py`, `capabilities.py`, `cmd_capabilities.py`, the 3 schemas of T-1, and `skills/app-recreate/SKILL.md`.
3. Write your module so that it runs alone. Test it directly in your own test file until T-1 lands.
4. When your module and its tests are complete, run `git fetch` and look at `fleet/recreate`. If `skills/app-recreate/scripts/recreate.py` is there, rebase on it, connect your command to the entry, and run the Check of your ticket.
5. If T-1 is not on `fleet/recreate` at that time, send `NOTE: ready, needs T-1` and end your turn. The orchestrator tells you when T-1 lands.
6. T-10: T-3 and T-4 are also in work. Define your own input types. Do not import a module of T-3 or T-4 before it is on `fleet/recreate`.
7. T-11: T-5 is also in work. Write the teammate files and the roster tests from the spec. Do not depend on the code of T-5.
8. Do not drop your worktree before the finish step. If the land step fails, run `horch ledger finish` again 1 time.

## Shared paths (decided by the orchestrator)

- The clean files of a unit are in `K/units/<U>/out/`. A path in a fix entry is relative to `K`, for example `units/<U>/out/src/app.py`.
- The copied-text check of T-7 compares against `C/quarantine/src` only. T-14 adds the handed-off specs as a second reference set.
- The redaction marker is `[REDACTED:<kind>]`, in capitals. T-5 writes it. T-10 detects it by the word `REDACTED`.
- T-10 maps each asset `slot_id` of T-1 to a clean ID `<kind>-<first 10 hex of sha256(slot_id)>`. The map stays on `C`.

## Complexity thresholds (decided by the orchestrator)

- The default `scopeDepthRatio` of 1.3 fails a flat Python function of 3 lines. `skills/hark/engine/.static-analysisrc.json` records the same fact and sets warn 2.75 and error 3.25.
- The T-1 worker adds a `.static-analysisrc.json` for the new recreate code with `scopeDepthRatio` only: warn 2.75, error 3.25, with the reason in `$comment`. It covers the new recreate folders only, not the old code of `skill-intake`.
- No other worker adds or edits a threshold file. Each worker refactors its findings on every other metric at the defaults.
- A worker that finishes before T-1 lands ignores its `scopeDepthRatio` findings below 2.75 until it rebases on T-1.

## Result of T-5 for T-11, T-12 and T-14

- On macOS, `sandbox-exec` inside a Seatbelt profile fails with exit code 71. The observer uses the brokered mode: it writes a plan to `C/runs/`, and the controller runs `recreate observe-run --task T --plan C/runs/<name>.json`.
- CORRECTED: no teammate can run that command, because the forced sandbox of horch refuses an excluded command (ADR 0022). `recreate` prints the exact `observe-run` command, and the operator runs it. A later ticket can change this, if the operator decides it.

## Second early start: T-13, T-15 and T-16 (2026-12-07)

The operator asked for a wider fan-out. These 3 tasks started before their last blocker landed. Rules 1, 3 and 8 of the first section apply. On `fleet/recreate` now: T-1 to T-8, T-10, T-11.

- T-13 (stand-in backend): T-9 is in work in `/Users/mascott/projects/v1/multi-herdr/.worktrees/` (folder name starts with `T9-`). Read its capture schema and scenario schema there, read only. Build against those schemas with your own fixture captures. Do not import a module of T-9 before it is on `fleet/recreate`. When your work is complete and T-9 is not landed, send `NOTE: ready, needs T-9` and end your turn.
- T-15 (export and end-to-end test): build the export command and its tests now. It needs only the layout `K/units/<U>/out/` and the GATE 1 record of T-4. The full end-to-end test needs T-14. When the export is complete and T-14 is not landed, commit, send `NOTE: ready, needs T-14` and end your turn.
- T-16 (skill text, references, changelog): write the text for each command that is on `fleet/recreate` now. The text for T-9, T-12, T-13, T-14 and T-15 and the whole-feature verification come after those tasks land. When the first part is complete, commit, send `NOTE: ready, needs T-15` and end your turn. The observation step is an operator step: `recreate` prints the `observe-run` command and the operator runs it.

## Contract for T-14, from T-15

`C/units/<U>/verify.json` is `{"unit_id": U, "status": "passed"|"failed"|"blocked"|"needs-fix", "files": [{"path": "<path relative to K>", "sha256": "<hex>"}]}`. A path is `units/<U>/out/<f>` or `out/<f>`. `out/` is the shared clean scaffold in `K/out/`. The export reads `K/context.json` for the map from unit to capability. The export takes only a unit with status `passed`.
