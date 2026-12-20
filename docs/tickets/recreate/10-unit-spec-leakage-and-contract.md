# 10: Per-unit behavior-spec schema, typed-payload leakage scanner, one-way handoff, and clean-side shared contract

<!-- horch-ticket: 1 -->
**Persona:** primary `opus-hardening`, fallback `opus` · **Parallel:** yes
**Kind:** security
**Review:** full
**Check:** `python3 -m unittest discover -s tests/skills/app-recreate -p 'test_handoff_leakage.py' && python3 -m unittest discover -s scripts/skill-intake/tests && python3 scripts/comments/comment_lint.py check && python3 scripts/deadcode/dead_lint.py check`
**Skills:** `tdd`, `security-review`, `skill-intake`
**Own:** `skills/skill-intake/scripts/intakelib/recreate/app_scan.py`, `skills/skill-intake/scripts/intakelib/recreate/app_handoff.py`, `skills/skill-intake/scripts/intakelib/recreate/cmd_scan.py`, `skills/skill-intake/scripts/intakelib/recreate/cmd_handoff.py`, `skills/skill-intake/scripts/intakelib/recreate/cmd_contract.py`, `skills/app-recreate/schemas/app-unit-spec.schema.json`, `skills/app-recreate/schemas/app-contract.schema.json`, `tests/skills/app-recreate/test_handoff_leakage.py`
**Do not touch:** `skills/skill-intake/scripts/intakelib/scan.py`, `skills/skill-intake/scripts/intakelib/handoff.py`, `skills/skill-intake/schemas/behavior-spec.schema.json`, `skills/app-recreate/scripts/recreate.py`, `scripts/skill-intake/tests/`

Spec: `docs/specs/recreate.md` (Implementation Decision 8: Extended behavior-spec schema, leakage wall, and clean-side shared contract; User Stories 36–40).

## Goal

Enforce the per-unit clean-room wall (`C -> D -> K`) for application recreation: define the application-unit behavior-spec schema and clean-side shared contract schema, extend leakage scanning to handle typed `example_payloads` and `scenarios` without false positives while blocking source leaks, implement one-way SHA-256-verified unit handoff, and record the clean-side shared contract on `K`.

## Requirements

- **Clean-room and supply-chain constraints**: This is a clean-room rewrite. Never read `/Users/mascott/projects/rea` or `/Users/mascott/projects/v1/multi-herdr/ai_docs/research/rea/`. Standard-library Python 3.11+ only, zero third-party tools, zero code comments (ADR 0004), zero use of the prohibited API key environment variable (ADR 0008), plain printable ASCII only under `skills/skill-intake/`. Leave `skill-intake`'s `scan.py`, `handoff.py`, and `behavior-spec.schema.json` untouched.
- **Application-unit behavior-spec schema (`app-unit-spec.schema.json`)**: Support `spec_id`, `unit` metadata (`unit_id`, `capability_id`, `depends_on`, `wave`), `behaviors` (given/when/then rules), `state_model`, `ui_surface`, `test_seams`, `unknowns`, `asset_refs`, `public_contract`, typed `example_payloads`, `scenarios` (machine-checkable capability assertions with redacted inputs and expected outcomes), plus `provenance` and `review` (stripped at handoff).
- **Extended leakage scanner (`app_scan.py`, `cmd_scan.py`)**:
  - Scan drafts on `D` and artifacts on `K` (refusing `C` paths) against source fingerprints (from Ticket 01's unbounded fingerprints), sampled token shingles, `C`/`D` absolute paths, source names, and unredacted secret patterns.
  - Scan typed `example_payloads` and `scenarios` for source identifier fingerprints, sampled token shingles, `C`/`D` paths, and secrets WITHOUT firing prose `code-line` false positives on valid JSON data values, while keeping strict bans on code fences, diffs, decompiler terms, numbered listings, `code-line`, source paths, and leaked identifiers across all prose fields.
  - Expose `scan_unit_artifact(path, task)` and `scan_clean_text(text, task, allowed)` so Ticket 12 (clean briefs) and Ticket 13 (stand-in bundle handoff) reuse the exact same leakage wall.
- **One-way per-unit handoff (`app_handoff.py`, `cmd_handoff.py`)**:
  - Enforce `require_gate1_approved(task)` and allow only capabilities marked `build` to cross from `D/drafts/<unit>/` to `K/handoff/<unit>/` (ADR 0185).
  - Verify schema validity, `review.status == "approved"`, and clean leakage scan; strip `provenance` and `review`; write clean JSON and SHA-256 manifest `K/handoff/package.json` plus source-free `K/context.json` (carrying target language, dependency policy, asset slot IDs, and wave graph with zero source paths or source names).
  - Quarantine rejected drafts to `D/quarantine-cr/` and record incidents under `C/contaminated/incidents/`.
- **Clean-side shared contract (`cmd_contract.py`, `app-contract.schema.json`)**:
  - Validate and record the clean-side shared contract written on `K` (`K/contract.json`) before parallel unit writers begin, specifying the internal app's module layout, shared types/interfaces, test seams, asset-slot wiring, and build/test commands in fresh internal names, verifying it passes clean-side leakage checks and contains zero `C`/`D` paths.

## Steps

1. Write failing CLI tests in `tests/skills/app-recreate/test_handoff_leakage.py` covering: valid unit spec with typed `example_payloads` and JSON `scenarios` passing `recreate scan` and `recreate handoff` (no false positives), leakage rejection + quarantine on source identifiers / token shingles / `C` paths / code fences / unredacted secrets inside prose or payloads, refusal when GATE 1 is not approved or capability is marked `later`/`never`, SHA-256 handoff integrity verification, source-free `K/context.json`, and clean-side `recreate contract` validation.
2. Add `skills/app-recreate/schemas/app-unit-spec.schema.json` and `skills/app-recreate/schemas/app-contract.schema.json`.
3. Implement `app_scan.py`, `app_handoff.py`, `cmd_scan.py`, `cmd_handoff.py`, and `cmd_contract.py`.
4. Run the Check command and confirm all tests, `scripts/skill-intake/tests`, comment lint, and dead-code lint pass.

## Done when

The Check passes, valid unit specs with typed payloads and scenarios cross `D -> K` cleanly with stripped provenance and SHA-256 manifests, every leakage class is blocked and quarantined, and `recreate contract` validates the clean-side shared contract on `K`.
