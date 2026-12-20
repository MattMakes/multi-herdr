# 09: Web observation capture, bounded VLQ source-map decoder, HAR/bundle import, and scenario runner

<!-- horch-ticket: 1 -->
**Persona:** primary `opus-domain`, fallback `codex-sol` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `python3 -m unittest discover -s tests/skills/app-recreate -p 'test_web_observe.py' && python3 -m unittest discover -s scripts/skill-intake/tests -p 'test_repo_rules.py' && python3 scripts/comments/comment_lint.py check && python3 scripts/deadcode/dead_lint.py check`
**Skills:** `tdd`, `api-contracts`
**Own:** `skills/skill-intake/scripts/intakelib/recreate/sourcemap.py`, `skills/skill-intake/scripts/intakelib/recreate/web_observe.py`, `skills/skill-intake/scripts/intakelib/recreate/cmd_web.py`, `skills/app-recreate/schemas/web-capture.schema.json`, `skills/app-recreate/schemas/scenario.schema.json`, `tests/skills/app-recreate/test_web_observe.py`
**Do not touch:** `skills/skill-intake/scripts/intakelib/recreate/cdp.py`, `skills/skill-intake/scripts/intakelib/recreate/redact.py`, `skills/app-recreate/scripts/recreate.py`, `scripts/skill-intake/tests/`

Spec: `docs/specs/recreate.md` (Implementation Decision 6: Web observation and bundle recovery; User Stories 19, 24–26).

## Goal

Build web application observation (`recreate web`) on top of our own CDP client and secret redaction engine: capture navigation timelines, passive DOM, console/runtime errors, storage, redacted HTTP/WebSocket traffic, validated viewport screenshots, and SHA-256-verified loaded script bodies; decode source maps with an own bounded VLQ decoder; import offline HAR archives and local bundle folders without Chrome; and execute declarative scenario steps with coverage-unknown reporting.

## Requirements

- **Clean-room and supply-chain constraints**: This is a clean-room rewrite. Never read `/Users/mascott/projects/rea` or `/Users/mascott/projects/v1/multi-herdr/ai_docs/research/rea/`. Standard-library Python 3.11+ only (zero external bundlers, decompilers, HAR libraries, or browser wrappers; Chrome via `cdp.py` is the only permitted external program). All test fixtures (JavaScript bundles, source maps, HAR archives) are written by hand. Zero code comments (ADR 0004), zero use of the prohibited API key environment variable (ADR 0008), plain printable ASCII only under `skills/skill-intake/`.
- **Bounded VLQ source-map decoder (`sourcemap.py`)**:
  - Decode Source Map v3 JSON (`mappings`, `sources`, `names`, `sourceRoot`, `sourcesContent`) using an own bounded Base64-VLQ decoder supporting UTF-16 column offsets and resolving `sourceRoot` safely without path traversal.
  - Reject malformed VLQ sequences, integer overflow, negative indices, or oversized mappings with typed errors.
  - Recover coarse bundle module relationships from hand-written module tables and source maps without running external tools.
- **Web capture & offline HAR/bundle import (`web_observe.py`, `cmd_web.py`)**:
  - Support live capture via `cdp.py` (enforcing explicit `--allow-origin`, stripping URL credentials, applying `redact.py` to every recorded URL, header, body, DOM snapshot, storage snapshot, and console entry, setting `redacted: true` provenance flags) and offline import of saved HAR files or local bundle folders with 0 Chrome processes.
  - Capture navigation timelines, passive DOM structure, console/runtime diagnostics, browser storage state (with pre-script storage seeding for repeatable scenarios), HTTP transactions (redirect chains, sorted headers, bounded bodies), WebSocket frames, viewport screenshots (PNG header validated, height capped per ADR 0194), and loaded script bodies with independent SHA-256 verification.
  - Execute declarative scenario steps (`navigate`, `click`, `input`, `wait`, `assert`) with step-level evidence capture; cancel later steps on action failure while retaining completed observations and running context teardown.
  - Report every discovered route or entry point that no scenario reached as an explicit `coverage_unknowns` entry in the capture and scenario artifacts (`web-capture.schema.json`, `scenario.schema.json`).

## Steps

1. Write failing CLI tests in `tests/skills/app-recreate/test_web_observe.py` using hand-written fixtures (loopback mock CDP server from Seam 3, hand-written HAR file, hand-written JS bundle + v3 source map, malformed VLQ/overflow map, declarative scenario with a failing mid-step) verifying: redacted capture schema validity, PNG header validation and height cap, SHA-256 script provenance, bounded VLQ decoding and error rejection, offline HAR/bundle import with 0 Chrome processes, step cancellation on failure with cleanup and preserved earlier steps, and explicit coverage-unknown reporting.
2. Add `skills/app-recreate/schemas/web-capture.schema.json` and `skills/app-recreate/schemas/scenario.schema.json`.
3. Implement `sourcemap.py`, `web_observe.py`, and `cmd_web.py`.
4. Run the Check command and confirm all tests, plain-ASCII rules, comment lint, and dead-code lint pass.

## Done when

The Check passes, live mock-CDP observation and offline HAR/bundle import both emit schema-validated redacted captures, bounded VLQ source-map decoding handles valid and malformed inputs cleanly, and declarative scenarios cancel cleanly on step failure while reporting unreached routes as coverage unknowns.
