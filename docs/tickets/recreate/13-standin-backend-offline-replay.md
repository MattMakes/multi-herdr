# 13: Stand-in backend API/state inference and offline loopback replay server

<!-- horch-ticket: 1 -->
**Persona:** primary `backend-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `python3 -m unittest discover -s tests/skills/app-recreate -p 'test_standin.py' && python3 -m unittest discover -s scripts/skill-intake/tests -p 'test_repo_rules.py' && python3 scripts/comments/comment_lint.py check && python3 scripts/deadcode/dead_lint.py check`
**Skills:** `tdd`, `api-contracts`
**Own:** `skills/skill-intake/scripts/intakelib/recreate/standin.py`, `skills/skill-intake/scripts/intakelib/recreate/cmd_standin.py`, `skills/app-recreate/schemas/standin-bundle.schema.json`, `tests/skills/app-recreate/test_standin.py`
**Do not touch:** `skills/skill-intake/scripts/intakelib/recreate/web_observe.py`, `skills/skill-intake/scripts/intakelib/recreate/redact.py`, `skills/skill-intake/scripts/intakelib/recreate/app_scan.py`, `skills/app-recreate/scripts/recreate.py`, `scripts/skill-intake/tests/`

Spec: `docs/specs/recreate.md` (Implementation Decision 7; User Stories 27–29; Testing Decisions item 8).

## Goal

Build the stand-in backend generator and local offline loopback server (`recreate standin`) that infers an API operation surface and stateful CRUD behaviors from redacted recorded web traffic, passes secret redaction and clean-room leakage checks, reports exact endpoint coverage (`stateful`, `static-replay`, `unmodeled`), and replays web scenarios deterministically offline on `127.0.0.1:0`.

## Requirements

- **Clean-room and supply-chain constraints**: This is a clean-room rewrite. Never read `/Users/mascott/projects/rea` or `/Users/mascott/projects/v1/multi-herdr/ai_docs/research/rea/`. Standard-library Python 3.11+ (`http.server`) only, zero third-party web frameworks or mock servers, zero code comments (ADR 0004), zero use of the prohibited API key environment variable (ADR 0008), plain printable ASCII only under `skills/skill-intake/`.
- **Refusal on unredacted captures**: Refuse any web capture input that lacks `redacted: true` or carries unresolved sensitivity flags (exit code 2 with clear diagnostic).
- **Traffic-to-API & stateful CRUD inference (`standin.py`)**:
  - Group recorded HTTP transactions from `web-capture.schema.json` by HTTP method, origin, and inferred path template (normalizing resource ID segments), recording explicit exclusions for malformed or unsupported exchanges.
  - Infer initial resource state and stateful create (`POST`), read (`GET`), update (`PUT`/`PATCH`), and delete (`DELETE`) rules from chronological write-followed-by-read sequences, preserving observed value spellings, status codes, content types, and generated-field shapes.
  - Emit a coverage manifest classifying every recorded endpoint as `stateful`, `static-replay`, or `unmodeled`, plus exclusions.
- **Clean-room handoff packaging (`standin-bundle.schema.json`)**:
  - Package the inferred API contract, initial state, and coverage manifest into a self-contained stand-in bundle, run `redact.py` and `app_scan.py` leakage checks before copying it to `K/standin/`, and refuse handoff if any leak or secret is detected.
- **Offline loopback replay server (`cmd_standin.py`)**:
  - Serve the stand-in bundle on `127.0.0.1:0` (printing the bound port/URL as JSON) using Python's standard-library `http.server` with zero external network access.
  - Provide a control endpoint (e.g., `POST /__standin/reset`) or clean restart hook to reset in-memory resource state between scenarios so every scenario replays repeatably.
  - Provide `recreate standin build`, `recreate standin serve`, and `recreate standin replay` CLI subcommands.

## Steps

1. Write failing CLI tests in `tests/skills/app-recreate/test_standin.py` using hand-written recorded HTTP read/create/update/delete traffic fixtures covering: refusal on unredacted capture, stateful POST -> GET -> PUT -> DELETE -> GET replay against the loopback server, state reset restoring initial state between scenarios, `stateful` / `static-replay` / `unmodeled` coverage manifest accuracy, and leakage-check rejection when source identifiers or secrets appear in the capture.
2. Add `skills/app-recreate/schemas/standin-bundle.schema.json`.
3. Implement `standin.py` and `cmd_standin.py`.
4. Run the Check command and confirm all tests, plain-ASCII rules, comment lint, and dead-code lint pass.

## Done when

The Check passes, unredacted captures are refused, inferred stateful CRUD scenarios replay deterministically offline on loopback with state reset, and the coverage manifest classifies every endpoint accurately.
