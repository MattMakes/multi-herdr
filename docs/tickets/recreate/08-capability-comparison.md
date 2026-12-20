# 08: Capability comparison command (`recreate compare`) and incremental GATE 1 packet

<!-- horch-ticket: 1 -->
**Persona:** primary `backend-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `python3 -m unittest discover -s tests/skills/app-recreate -p 'test_compare.py' && python3 -m unittest discover -s scripts/skill-intake/tests -p 'test_repo_rules.py' && python3 scripts/comments/comment_lint.py check && python3 scripts/deadcode/dead_lint.py check`
**Skills:** `tdd`, `api-contracts`
**Own:** `skills/skill-intake/scripts/intakelib/recreate/compare.py`, `skills/skill-intake/scripts/intakelib/recreate/cmd_compare.py`, `skills/app-recreate/schemas/capability-compare.schema.json`, `tests/skills/app-recreate/test_compare.py`
**Do not touch:** `skills/app-recreate/scripts/recreate.py`, `skills/skill-intake/scripts/intakelib/recreate/capabilities.py`, `scripts/skill-intake/tests/`

Spec: `docs/specs/recreate.md` (Implementation Decision 10: Capability comparison command; User Stories 51–52; Testing Decisions item 6).

## Goal

Implement `recreate compare <outside-list> <internal-list>` so the operator can compare an outside app's capability list against an internal app's capability list (or two revisions of an outside app), see exact `only_outside`, `only_inside`, and `in_both` groups, and feed new or changed capabilities into an incremental GATE 1 selection packet.

## Requirements

- **Clean-room and supply-chain constraints**: This is a clean-room rewrite. Never read `/Users/mascott/projects/rea` or `/Users/mascott/projects/v1/multi-herdr/ai_docs/research/rea/`. Standard-library Python 3.11+ only, zero third-party tools, zero code comments (ADR 0004), zero use of the prohibited API key environment variable (ADR 0008), plain printable ASCII only under `skills/skill-intake/`.
- **Comparison contract (`compare.py`, `capability-compare.schema.json`)**:
  - Validate both input JSON files against `capability-list.schema.json` (failing with exit code 2 on invalid input).
  - Match capabilities by stable `capability_id`, plus an optional `--map <file>` JSON mapping table (`{"outside_id": "internal_id"}`) so the internal app never needs to adopt outside naming.
  - Report three deterministic sorted groups on stdout JSON (and a concise count summary on stderr):
    - `only_outside`: capabilities present in the outside list and absent from the internal list.
    - `only_inside`: capabilities present in the internal list and absent from the outside list.
    - `in_both`: capabilities matched across both lists, each tagged `unchanged`, `changed`, or `unknown_coverage` by comparing normalized behavior rules and coverage unknowns.
- **Incremental GATE 1 selection packet (`cmd_compare.py`)**:
  - Support `--out-selection <path>` to emit a ready-to-review incremental GATE 1 packet listing every `only_outside` and `changed` capability with `decision: "pending"` so the operator can grow the internal app after a new outside commit without coupling the internal app to the outside project.

## Steps

1. Write failing CLI tests in `tests/skills/app-recreate/test_compare.py` using hand-written pairs of capability lists covering: additions (`only_outside`), removals/internal-only extensions (`only_inside`), unchanged matches, changed behavior rules, `unknown_coverage` tagging, optional `--map` ID mapping, `--out-selection` incremental packet generation, and schema validation error handling.
2. Add `skills/app-recreate/schemas/capability-compare.schema.json`.
3. Implement `compare.py` and `cmd_compare.py`.
4. Run the Check command and confirm all tests, plain-ASCII rule, comment lint, and dead-code lint pass.

## Done when

The Check passes, `recreate compare` produces deterministic schema-validated JSON with `only_outside`, `only_inside`, and `in_both` (`unchanged`/`changed`/`unknown_coverage`), supports optional ID mapping, and writes incremental GATE 1 selection packets.
