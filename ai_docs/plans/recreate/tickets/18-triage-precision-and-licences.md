# 18: Triage precision on application code, and licence detection in a licence folder

<!-- horch-ticket: 1 -->
**Persona:** primary `opus-hardening`, fallback `opus` · **Parallel:** yes
**Kind:** fix
**Review:** light
**Check:** `python3 -m unittest discover -s tests/skills/app-recreate -p 'test_*.py' && python3 -m unittest discover -s scripts/skill-intake/tests && python3 scripts/comments/comment_lint.py check && python3 scripts/deadcode/dead_lint.py check`
**Skills:** `tdd`, `security-review`
**Own:** `skills/skill-intake/scripts/intakelib/recreate/app_triage.py`, `skills/skill-intake/scripts/intakelib/recreate/cmd_triage.py`, `skills/skill-intake/scripts/intakelib/recreate/acquire_app.py`, `skills/skill-intake/scripts/intakelib/recreate/gate1.py`, `tests/skills/app-recreate/test_triage_precision.py`
**Do not touch:** `skills/skill-intake/scripts/intakelib/recreate/capabilities.py`, `skills/skill-intake/scripts/intakelib/recreate/graph.py`, `skills/skill-intake/scripts/intakelib/recreate/tokenizer.py`, `skills/skill-intake/scripts/intakelib/sweep.py`, `skills/skill-intake/scripts/intakelib/verify.py`

Spec: `docs/specs/recreate.md` (security triage and GATE 1; licence report).

## Goal

`triage` gives a correct GATE 1 packet on a normal application, and the licence report finds each licence text and notice file.

## Context

A trial on a real repository gave the facts below. The report is `/Users/mascott/projects/v1/multi-herdr/ai_docs/research/recreate-trial/01-rea-trial.md` (defects D1, D2, D6, D11). Do not read `/Users/mascott/projects/rea` and do not read `ai_docs/research/rea/`. If `gate1.py` has a different name on `fleet/recreate`, own that file.

- D1: 55 of 56 malicious findings are a whole-environment read with the note "the flow cannot be decided". 40 are in test files. The network side matched lines that are not network calls. `triage` exits 4 and stops a normal application.
- D2: licence texts in a folder `licenses/` and the files `THIRD_PARTY_NOTICES.md` and `DISCLAIMER.md` got the role `asset`. The licence report said `permissive` with no notices, and the files became `copy` asset slots.
- D6: 2344 findings of INJ-01 are in text of scripts that need U+200C or U+200D for correct spelling (for example Persian, Arabic, Bengali, Malayalam).
- D11: empty submodule folders do not show as a coverage gap.

## Decisions (orchestrator)

- An undecided flow is not malicious for application code. It is a `high` finding that the operator must acknowledge at GATE 1. Reason: the outside code is never installed, and it runs only in the sandboxed runner. A flow that the analysis proves from the whole environment to a network call stays malicious.
- A finding in a test file has the same class, but the packet groups findings by file role, so that the operator sees source files first.
- The skill sweep and its verdicts do not change.

## Steps

1. Write failing tests in `test_triage_precision.py` for each fact, with hand-written fixtures.
2. Apply the decisions above for D1. Make the network matcher need a call form, not a bare word.
3. D2: a file in a folder named `licenses`, `licences` or `LICENSES`, and a file with a name like `COPYING*`, `NOTICE*`, `THIRD_PARTY_NOTICES*`, `DISCLAIMER*` gets the role `manifest`. The licence report lists each one, classes each known licence text (at least MIT, BSD, Apache-2.0, GPL, LGPL, AGPL, MPL), and sets a flag when a copyleft licence is present. None of these files becomes an asset slot.
4. D6: U+200C and U+200D between 2 letters of a script that uses them are not INJ-01 findings. Every other case stays a finding.
5. D11: an empty folder that `.gitmodules` names is a global coverage unknown, and `coverage.complete` is false.

## Constraints

- No third-party library. No code comments.
- The tests of `skill-intake` stay green: 416 of 416.
- Do not drop your worktree before the finish step. If `test_roles` fails with a timeout in the land step, run finish again 1 time.
- Complexity: read the section Complexity thresholds of `/Users/mascott/projects/v1/multi-herdr/ai_docs/plans/recreate/early-start.md`.

## Done when

The Check passes, and each fixture test of step 1 passes.

## Report

Send the summary with `horch ledger done`.
