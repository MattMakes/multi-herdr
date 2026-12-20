# 04: Application-code security triage profile and GATE 1 operator selection gate

<!-- horch-ticket: 1 -->
**Persona:** primary `opus-hardening`, fallback `opus` · **Parallel:** yes
**Kind:** security
**Review:** full
**Check:** `python3 -m unittest discover -s tests/skills/app-recreate -p 'test_triage_gate1.py' && python3 -m unittest discover -s scripts/skill-intake/tests && python3 scripts/comments/comment_lint.py check && python3 scripts/deadcode/dead_lint.py check`
**Skills:** `tdd`, `security-review`, `skill-intake`
**Own:** `skills/skill-intake/scripts/intakelib/recreate/app_triage.py`, `skills/skill-intake/scripts/intakelib/recreate/gate1.py`, `skills/skill-intake/scripts/intakelib/recreate/cmd_triage.py`, `skills/skill-intake/scripts/intakelib/recreate/cmd_gate1.py`, `skills/app-recreate/schemas/app-triage.schema.json`, `skills/app-recreate/schemas/gate1-decision.schema.json`, `tests/skills/app-recreate/test_triage_gate1.py`
**Do not touch:** `skills/skill-intake/scripts/intakelib/triage.py`, `skills/skill-intake/scripts/intakelib/sweep.py`, `skills/skill-intake/scripts/intakelib/licensing.py`, `skills/app-recreate/scripts/recreate.py`, `scripts/skill-intake/tests/`

Spec: `docs/specs/recreate.md` (Implementation Decision 4; User Stories 1, 30–35, 44).

## Goal

Build the application-code security triage profile (`recreate triage`) and the GATE 1 operator pause and decision gate (`recreate gate1`) without altering `skill-intake`'s skill-harvest triage rules.

## Requirements

- **Clean-room and supply-chain constraints**: This is a clean-room rewrite. Never read `/Users/mascott/projects/rea` or `/Users/mascott/projects/v1/multi-herdr/ai_docs/research/rea/`. Standard-library Python 3.11+ only, zero third-party tools, zero code comments (ADR 0004), zero use of the prohibited API key environment variable (ADR 0008), plain printable ASCII only under `skills/skill-intake/`.
- **Application triage profile (`app_triage.py`, `cmd_triage.py`)**:
  - Separate application-code triage from `intakelib/triage.py` so skill harvests remain 100% unchanged.
  - Keep all never-acceptable security rules: hidden prompt-injection / invisible / bidi / tag-character smuggling, credential / keychain / full-environment exfiltration, decode-then-run execution, prohibited API key access, and malicious-intent abort.
  - Treat normal application constructs (HTTP/network clients, application config environment reads, build scripts, source copyright headers, declared dependencies) as recorded facts and declared capabilities rather than automatic removal or abort findings.
  - Expose a reusable `scan_app_tree(root, declared_capabilities=None)` helper that Ticket 14 can also call during GATE 2 re-sweep.
  - Produce the GATE 1 packet (`C/gate1-packet.json`, validated by `app-triage.schema.json`) combining the capability list, full licence summary (never auto-aborting on copyleft, missing, or restrictive licences), asset manifest, security triage summary, detected primary language, and dependency cycles (from `C/graph.json` when present). Abort only on malicious findings or fatal acquisition/triage integrity violations; otherwise pause in `awaiting-operator` status.
- **GATE 1 operator decision gate (`gate1.py`, `cmd_gate1.py`)**:
  - Validate and persist the operator's GATE 1 decision (`C/gate1-decision.json`, schema `gate1-decision.schema.json`): `proceed` (`true`/`false`), `target_language` (defaults to outside source's primary language when omitted), `destination_path` (absolute path verified strictly outside the current `multi-herdr` repository and outside `C`/`D`/`K`), `dependency_policy` (`stdlib-only`, `approved-list`, or `any-vetted` with optional `allowed_dependencies`), and per-capability dispositions (`build`, `later`, `never`) covering every capability in `C/capabilities.json`.
  - Provide `require_gate1_approved(task)` that refuses downstream stages unless `proceed` is `true`, `destination_path` is valid and outside `multi-herdr`, and at least 1 capability is marked `build`.

## Steps

1. Write failing CLI tests in `tests/skills/app-recreate/test_triage_gate1.py` covering: normal app HTTP/config/build constructs recorded as facts (not aborts), never-acceptable prompt-injection/bidi/credential-exfil/decode-then-run findings flagged and aborting on malicious intent, copyleft/restrictive/missing licences surfaced at GATE 1 without auto-abort, operator decision with `build`/`later`/`never` + default `target_language` + refused `destination_path` inside `multi-herdr` + refused `proceed: false` + refused zero `build` capabilities.
2. Add `skills/app-recreate/schemas/app-triage.schema.json` and `skills/app-recreate/schemas/gate1-decision.schema.json`.
3. Implement `app_triage.py`, `gate1.py`, `cmd_triage.py`, and `cmd_gate1.py`.
4. Run the Check command and confirm all new tests, the full `scripts/skill-intake/tests` suite, comment lint, and dead-code lint pass.

## Done when

The Check passes, application triage permits declared normal app constructs while blocking never-acceptable threats, licences pause for operator decision instead of auto-aborting, and GATE 1 rejects invalid destinations, `proceed: false`, or empty `build` selections.
