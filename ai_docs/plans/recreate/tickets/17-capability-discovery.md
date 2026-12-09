# 17: Capabilities are features, not folders: entry points, layer merge, test exclusion and a curation step

<!-- horch-ticket: 1 -->
**Persona:** primary `opus-domain`, fallback `opus` · **Parallel:** yes
**Kind:** fix
**Review:** light
**Check:** `python3 -m unittest discover -s tests/skills/app-recreate -p 'test_*.py' && python3 -m unittest discover -s scripts/skill-intake/tests -p 'test_repo_rules.py' && python3 scripts/comments/comment_lint.py check && python3 scripts/deadcode/dead_lint.py check`
**Skills:** `tdd`, `codebase-design`
**Own:** `skills/skill-intake/scripts/intakelib/recreate/capabilities.py`, `skills/skill-intake/scripts/intakelib/recreate/cmd_capabilities.py`, `skills/skill-intake/scripts/intakelib/recreate/tokenizer.py`, `skills/skill-intake/scripts/intakelib/recreate/graph.py`, `skills/skill-intake/scripts/intakelib/recreate/cmd_graph.py`, `skills/skill-intake/scripts/intakelib/recreate/curate.py`, `skills/skill-intake/scripts/intakelib/recreate/cmd_curate.py`, `skills/app-recreate/schemas/capability-edits.schema.json`, `tests/skills/app-recreate/test_capability_discovery.py`
**Do not touch:** `skills/skill-intake/scripts/intakelib/recreate/app_triage.py`, `skills/skill-intake/scripts/intakelib/recreate/acquire_app.py`, `scripts/skill-intake/tests/`

Spec: `docs/specs/recreate.md` (capability list and GATE 1).

## Goal

On a layered repository, the capability list names features that an operator can choose at GATE 1, and a contaminated-side analyst can correct the list before GATE 1.

## Context

A trial on a real repository of 10,398 files gave 88 capabilities. The report is `/Users/mascott/projects/v1/multi-herdr/ai_docs/research/recreate-trial/01-rea-trial.md` (defects D3, D4, D5, D7, D8). It describes our tool. Do not read `/Users/mascott/projects/rea` and do not read `ai_docs/research/rea/`.

Facts from the trial:
- A capability is a top-level folder. The folders `domain` (1364 behaviors) and `application` (467) hold parts of about 36 features. A subfolder `<layer>/<name>/` did not go to the capability `<name>`.
- Test-tool config files, `docs`, `website`, `scripts` became capabilities.
- No capability names a command of the command-line entry that the package manifest declares.
- 1182 of 4280 behaviors say "no named definition found": the extractor misses `export const name = (...) =>`.
- 411 of 989 unit edges come only from test files. 1 cycle then holds 71 of 88 capabilities.
- After `graph`, the global unknown "depends_on is empty" stays in `capabilities.json`.
- `capabilities` prints 1.17 MB on stdout and `graph` prints 10.6 MB.

## Steps

1. Write failing tests in `test_capability_discovery.py` with a hand-written layered fixture repository for each fact above.
2. Layer merge: a file in `<layer>/<name>/` goes to the capability `<name>` when a capability or a sibling layer has that name. Record the rule that placed each file.
3. Classes: give each capability a `kind`: `feature`, `entry`, `support`, `tooling`, `docs`. Only `feature` and `entry` are offered for `build` at GATE 1 by default. Add the field in a way that keeps old readers valid.
4. Entry points: read the declared entries of the manifests (for example `bin`, `scripts`, `main`, console scripts) and list each entry and each subcommand that the tokenizer can find as a behavior of an `entry` capability.
5. Tokenizer: find exported arrow functions and exported constants.
6. Graph: an edge that comes only from test files is not a capability dependency. Keep it in `graph.json` under a separate key.
7. `graph` removes the stale unknown when it fills `depends_on`.
8. stdout: `capabilities` and `graph` print the path of the artifact and a summary of at most 40 lines. `--json` prints the full artifact.
9. Curation: add `recreate curate --task T --edits FILE`. The edits file (schema `capability-edits.schema.json`) can merge, split, rename and drop capabilities, and set `kind`, `title` and `summary`. The command validates it, applies it, records who made each edit, and refuses an edit after GATE 1 is approved. An analyst on the contaminated side writes this file.

## Constraints

- Changes to `capability-list.schema.json` are additive only. Other tasks in work read it.
- No third-party library. No code comments.
- Do not drop your worktree before the finish step. If `test_roles` fails with a timeout in the land step, run finish again 1 time.
- Complexity: read the section Complexity thresholds of `/Users/mascott/projects/v1/multi-herdr/ai_docs/plans/recreate/early-start.md`.

## Done when

The Check passes, and the fixture test shows: layered files are in the feature capability, test-only edges make no cycle, arrow exports are found, and `curate` applies and refuses as step 9 says.

## Report

Send the summary with `horch ledger done`.
