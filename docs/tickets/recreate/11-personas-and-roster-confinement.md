# 11: Add `app-recreator` and `intake-observer` personas, confine `skill-importer`, and extend Rust roster security tests

<!-- horch-ticket: 1 -->
**Persona:** primary `opus-hardening`, fallback `opus` · **Parallel:** yes
**Kind:** security
**Review:** full
**Check:** `cargo test -p horch-core --test all intake_roster:: && cargo test -p horch-core --test all skills_catalog:: && cargo test -p horch-core --test all baseline_oracles:: && cargo test -p horch-core --test all golden_prompts:: && just teammates-check && python3 scripts/comments/comment_lint.py check && python3 scripts/deadcode/dead_lint.py check`
**Skills:** `tdd`, `security-review`, `rust-testing`
**Own:** `teammates/app-recreator.md`, `teammates/intake-observer.md`, `teammates/skill-importer.md`, `teammates/intake-auditor.md`, `teammates/intake-analyst.md`, `teammates/intake-sanitizer.md`, `teammates/intake-writer.md`, `teammates/intake-reviewer.md`, `teammates/README.md`, `crates/horch-core/tests/intake_roster.rs`, `crates/horch-core/tests/skills_catalog.rs`, `crates/horch-core/tests/baseline_oracles.rs`, `crates/horch-core/tests/golden_prompts.rs`
**Do not touch:** `crates/horch-core/tests/golden/worker-intake-writer-task.txt`, `crates/horch-core/src/`, `skills/`

Spec: `docs/specs/recreate.md` (Implementation Decisions 1 and 5; User Stories 2, 53; Test Seam 2; Testing Decisions item 10).

## Goal

Add the offered controller persona `app-recreator` and hidden contaminated-side role persona `intake-observer`, tighten `skill-importer` so it can never spawn `intake-observer`, expand the 5 shared `intake-*` personas symmetrically across both `~/.local/state/skill-intake` and `~/.local/state/app-recreate` while preserving strict side isolation, and pin every static confinement invariant in Rust tests.

## Requirements

- **Clean-room and supply-chain constraints**: This is a clean-room rewrite. Never read `/Users/mascott/projects/rea` or `/Users/mascott/projects/v1/multi-herdr/ai_docs/research/rea/`. Zero new Rust crate dependencies, zero code comments in Rust test code (ADR 0004), zero use of the prohibited API key environment variable (ADR 0008).
- **`teammates/app-recreator.md`** (offered everywhere):
  - Claude Opus, `effort: high`, `system_prompt: sr_eng_system_prompt`, `base: fleet-worker`, `horch_access: full`, `fallbacks: []`, `skills: [app-recreate, skill-intake]`, no subagents (`disallowed_tools` includes `Agent`, `WebFetch`, `WebSearch`, `NotebookEdit`, and `Read(~/.local/state/app-recreate/contaminated/*/quarantine/**)`).
  - Static sandbox `allowRead` / `allowWrite` scoped narrowly to `~/.local/state/app-recreate` (do NOT grant arbitrary filesystem write roots; destination export outside writable roots prints the operator command per Spec section 10).
  - `spawn_only`: explicitly `["intake-auditor", "intake-observer", "intake-analyst", "intake-sanitizer", "intake-writer", "intake-reviewer"]`.
  - Apply the nested macOS Seatbelt finding from Ticket 05 (`runner.py`): state whether `intake-observer` runs the sandboxed runner directly or submits declarative observation plans for `app-recreator` to execute while keeping Read-deny on `quarantine/`.
- **`teammates/intake-observer.md`** (`offered: false`):
  - Claude Opus, `effort: medium`, `system_prompt: sr_eng_system_prompt`, `base: report-worker`, `horch_access: report`, `fallbacks: []`, `skills: [app-recreate, skill-intake]`, no subagents, no web-fetch/web-search/MCP tools (`mcp_servers: {}`).
  - Sandbox allows reading `~/.local/state/app-recreate/contaminated` and writing ONLY `~/.local/state/app-recreate/contaminated` (or scoped `runs/` and `status/` subpaths as enforced by `intake_roster.rs` and Claude sandbox rules), explicitly denying `~/.local/state/app-recreate/drafts`, `~/.local/state/app-recreate/clean`, all `~/.local/state/skill-intake/*` roots, and credential directories (`~/.ssh`, `~/.aws`, `~/.config`, `~/Library/Keychains`).
- **`teammates/skill-importer.md`**: Change `spawn_only` from `["intake-*"]` to `["intake-auditor", "intake-analyst", "intake-sanitizer", "intake-writer", "intake-reviewer"]` so a skill harvest can never spawn `intake-observer`. Keep all other `skill-importer` behavior identical.
- **5 shared `teammates/intake-*.md` personas**: Add `app-recreate` to `skills: [app-recreate, skill-intake]` and expand static `sandbox` (`allowRead`, `allowWrite`, `denyRead`) and `disallowed_tools` path rules symmetrically across both `~/.local/state/skill-intake` and `~/.local/state/app-recreate`, keeping contaminated, drafts, and clean strictly isolated under both bases.
- **Rust tests & docs**:
  - Update `crates/horch-core/tests/intake_roster.rs` to pin all 8 personas (`skill-importer`, `app-recreator`, `intake-observer`, and the 5 shared `intake-*` roles), explicitly asserting `skill-importer.may_spawn("intake-observer") == false`, `app-recreator.may_spawn("intake-observer") == true`, `intake-observer.offered == false`, `fallbacks.is_empty()`, `horch_access`, sandbox isolation on both state bases, and Read-deny on `quarantine/`.
  - Add `"app-recreator"` and `"intake-observer"` in alphabetical order to `SKIP_NEW_TEAMMATES` in BOTH `crates/horch-core/tests/skills_catalog.rs` and `crates/horch-core/tests/baseline_oracles.rs` (do not create new oracle files).
  - If `the_report_worker_briefing_matches_its_golden` in `crates/horch-core/tests/golden_prompts.rs` sees the added `app-recreate` skill on `intake-writer`, update the test in `golden_prompts.rs` with a named transformation block stating the reason per ADR 0123 — NEVER overwrite `crates/horch-core/tests/golden/worker-intake-writer-task.txt`.
  - Document `app-recreator` and `intake-observer` in `teammates/README.md`.

## Steps

1. Inspect Ticket 05's nested macOS Seatbelt finding in `skills/skill-intake/scripts/intakelib/recreate/runner.py`.
2. Write `teammates/app-recreator.md` and `teammates/intake-observer.md`; update `teammates/skill-importer.md`, the 5 `teammates/intake-*.md` files, and `teammates/README.md`.
3. Update `crates/horch-core/tests/intake_roster.rs`, `skills_catalog.rs`, `baseline_oracles.rs`, and `golden_prompts.rs` (without overwriting the frozen golden file).
4. Run the Check command and confirm all 4 Rust test suites, `just teammates-check`, comment lint, and dead-code lint pass.

## Done when

The Check passes, `horch teammates --check` succeeds, `skill-importer` cannot spawn `intake-observer`, `app-recreator` is offered everywhere with strict quarantine Read-deny and narrow write sandbox, and all 6 intake roles launch sandboxed with symmetric two-base isolation.
