# 14: Per-unit GATE 2 verification, bounded fix loop, failure isolation, and final report

<!-- horch-ticket: 1 -->
**Persona:** primary `opus-hardening`, fallback `opus` · **Parallel:** yes
**Kind:** security
**Review:** full
**Check:** `python3 -m unittest discover -s tests/skills/app-recreate -p 'test_gate2_isolation.py' && python3 -m unittest discover -s scripts/skill-intake/tests && python3 scripts/comments/comment_lint.py check && python3 scripts/deadcode/dead_lint.py check`
**Skills:** `tdd`, `security-review`, `skill-intake`
**Own:** `skills/skill-intake/scripts/intakelib/recreate/gate2.py`, `skills/skill-intake/scripts/intakelib/recreate/app_report.py`, `skills/skill-intake/scripts/intakelib/recreate/cmd_verify.py`, `skills/skill-intake/scripts/intakelib/recreate/cmd_report.py`, `skills/app-recreate/schemas/unit-verify.schema.json`, `skills/app-recreate/schemas/app-report.schema.json`, `tests/skills/app-recreate/test_gate2_isolation.py`
**Do not touch:** `skills/skill-intake/scripts/intakelib/verify.py`, `skills/skill-intake/scripts/intakelib/report.py`, `skills/app-recreate/scripts/recreate.py`, `scripts/skill-intake/tests/`

Spec: `docs/specs/recreate.md` (Implementation Decision 9: Per-unit GATE 2 and failure isolation; User Stories 43–48; Testing Decisions item 3).

## Goal

Build per-unit GATE 2 verification (`recreate verify`) combining handoff integrity, reviewer capability coverage, sandboxed offline capability/scenario execution (with stand-in backend for web units), application security re-sweep, multi-layer copied-text checking, and domain snapshot integrity — enforcing a 3-iteration source-blind fix loop, isolating failures so only the failed unit stops and its transitive dependents are marked `blocked`, and emitting the complete final report (`recreate report`).

## Requirements

- **Clean-room and supply-chain constraints**: This is a clean-room rewrite. Never read `/Users/mascott/projects/rea` or `/Users/mascott/projects/v1/multi-herdr/ai_docs/research/rea/`. Standard-library Python 3.11+ only, zero third-party tools, zero code comments (ADR 0004), zero use of the prohibited API key environment variable (ADR 0008), plain printable ASCII only under `skills/skill-intake/`. Leave `skill-intake`'s `verify.py` and `report.py` untouched.
- **Per-unit GATE 2 checks (`gate2.py`, `cmd_verify.py`, `unit-verify.schema.json`)**:
  - Evaluate each unit independently and write `C/units/<unit>/verify.json` recording per-check results and exact SHA-256 digests of every verified clean-side file of that unit:
    1. **Handoff integrity**: unit's handed-off spec in `K/handoff/` matches its recorded SHA-256.
    2. **Reviewer coverage**: every behavior rule and acceptance test criterion of the unit spec has a reviewer `pass` verdict in `K/units/<unit>/review.json`.
    3. **Sandboxed offline capability verification**: execute reviewer-recorded unit test commands and capability scenario replays inside the offline OS sandbox (refusing with unverified status if sandbox is unavailable; starting the local `standin.py` loopback server on `127.0.0.1:0` with external network off for web units). Pass strictly by capability behavior and passing tests, never requiring exact output/layout/name equality with the outside app.
    4. **Application security re-sweep**: call `app_triage.scan_app_tree` keeping all never-acceptable rules while permitting declared application capabilities.
    5. **Multi-layer copied-text check**: call `copied_text.py` against quarantined outside source files and handed-off specs.
    6. **Domain snapshot integrity**: verify zero unresolved unit-scoped or task-level domain incidents.
- **Bounded fix loop & source-blind fixes**:
  - When copied-text check or security re-sweep fails a unit and the unit has completed fewer than 3 fix iterations, write `K/units/<unit>/fixes.json` (naming ONLY clean-side file path, line range, and check kind/rule ID — never source text, source paths, or matched excerpts) and mark the unit `needs-fix` with its iteration counter incremented.
  - Once a unit fails after 3 fix iterations (or hits an unfixable failure such as tampering/missing handoff), mark ONLY that unit `failed`.
- **Failure isolation across the dependency graph**:
  - Read `C/graph.json` and mark every transitive dependent of a `failed` unit as `blocked` (recording the failed upstream `unit_id`).
  - Independent units remain unaffected and continue to `passed`.
- **Final report (`app_report.py`, `cmd_report.py`, `app-report.schema.json`)**:
  - Emit `C/report.json` and `C/report.md` summarizing every capability/unit's exact final outcome (`passed`, `failed`, `blocked`, `later`, `never`), failure or block reasons, verification log references, copied-text and security summaries, and coverage unknowns.

## Steps

1. Write failing CLI tests in `tests/skills/app-recreate/test_gate2_isolation.py` covering a multi-unit fixture with: an independent passing unit (different names/layout from outside app, proving capability-based pass), a failing unit hitting the copied-text check -> bounded 3-iteration source-blind `fixes.json` loop -> `failed`, a downstream unit depending on the failing unit automatically marked `blocked` (citing the failed upstream unit), a `later` and a `never` capability, a web unit verified offline against a stand-in backend, and `recreate report` accurately listing all outcomes and zero source excerpts in `K/units/*/fixes.json`.
2. Add `skills/app-recreate/schemas/unit-verify.schema.json` and `skills/app-recreate/schemas/app-report.schema.json`.
3. Implement `gate2.py`, `app_report.py`, `cmd_verify.py`, and `cmd_report.py`.
4. Run the Check command and confirm all tests, `scripts/skill-intake/tests`, comment lint, and dead-code lint pass.

## Done when

The Check passes, per-unit GATE 2 enforces all 6 checks with a bounded 3-iteration source-blind fix loop, a failing unit stops only itself and blocks its transitive dependents while independent units pass, and `recreate report` records every outcome accurately.
