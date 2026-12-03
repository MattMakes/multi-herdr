# 02: Add browser rules and Codex execpolicy to worker briefings, ticket-writer, and `ticket-format.md`

<!-- horch-ticket: 1 -->
**Persona:** primary `rust-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `cargo test -p horch-core --test golden_prompts && cargo test -p horch-core --test baseline_oracles && cargo test -p horch --test briefing_commands`
**Skills:** `tdd`, `rust-testing`
**Own:** `teammates/_base/fleet-worker.md`, `teammates/_base/codex-execpolicy.md`, `teammates/ticket-writer.md`, `docs/specs/ticket-format.md`, `crates/horch-core/tests/golden_prompts.rs`, `crates/horch-core/tests/oracles/launch/`
**Do not touch:** `teammates/_base/fleet-orchestrator.md`, `crates/ui-prop-tester/`, `crates/horch-core/src/browser/`, `skills/`

Spec: `docs/specs/shared-chrome.md` (D10 worker briefing, ticket format, and Codex execpolicy; User Stories 40–41; Test Seam 3; ADR 0142).

## Goal

Waits for: PR 467 to land on `main`, and tickets `01` and `03` of `docs/tickets/shared-chrome/MAP.md` (so `horch browser endpoint`, `horch browser status`, and `horch browser stop` exist for `briefing_commands`).

Codify shared-browser and test-concurrency rules in `fleet-worker.md`, `ticket-writer.md`, and `docs/specs/ticket-format.md`, add Codex worker execpolicy rules allowing `horch browser endpoint` and `horch browser status` while forbidding `horch browser stop`, and update golden prompt tests and baseline launch oracles.

## Requirements

- **Worker briefing (`teammates/_base/fleet-worker.md`, D10)**:
  - Add explicit rules stating: workers never start, kill, or stop a browser by hand (`horch browser stop` is operator-only); workers never run two copies of a test command at the same time; workers using `chrome-devtools` MCP pass `isolatedContext` set to their role.
  - Mention `horch browser endpoint` and `horch browser status` cleanly so `crates/horch-core/src/roster/validation.rs` matches the new Codex execpolicy allow rules and `crates/horch/tests/briefing_commands.rs` validates every named command.
- **Codex worker execpolicy (`teammates/_base/codex-execpolicy.md`, D10, ADR 0142)**:
  - Add `prefix_rule` entries with `decision = "allow"` for `["horch", "browser", "endpoint"]` and `["horch", "browser", "status"]`.
  - Add a `prefix_rule` entry with `decision = "forbidden"` for `["horch", "browser", "stop"]`.
  - Do **not** add `["horch", "browser", "run-exclusive"]` to `allow` (ADR 0142 prohibits prefix-allowing arbitrary command wrappers).
- **Ticket-writer and ticket format contract (`teammates/ticket-writer.md`, `docs/specs/ticket-format.md`, D10)**:
  - State that no ticket step or `Check` command may instruct a worker to run two copies of a test command at the same time or to start/stop a browser by hand.
- **Golden prompt tests and baseline oracles (Test Seam 3)**:
  - Update `crates/horch-core/tests/golden_prompts.rs` (including `execpolicy_blocks_are_unchanged` and sanctioned worker briefing blocks) to pin the new `horch browser` execpolicy rules (and assert `run-exclusive` is absent from `allow`) and worker briefing rules.
  - Bless the affected `crates/horch-core/tests/oracles/launch/` files with `HORCH_BLESS=1 cargo test -p horch-core --test baseline_oracles`.
- **Zero comments**: Follow ADR 0004 in Rust test edits. Keep changes under ~400 lines of non-oracle edits.

## Test seam

Uses Test Seam 3 (`crates/horch-core/tests/golden_prompts.rs`, `crates/horch-core/tests/baseline_oracles.rs`, and `crates/horch/tests/briefing_commands.rs`). All tests run with 0 real Chrome processes.

## Steps

1. Confirm PR 467 and `shared-chrome` tickets `01` and `03` are on the base branch before editing.
2. Add failing assertions first in `crates/horch-core/tests/golden_prompts.rs` checking that Codex worker execpolicy allows `horch browser endpoint` and `horch browser status`, forbids `horch browser stop`, omits `horch browser run-exclusive`, and that rendered worker briefings carry the browser and test-concurrency rules.
3. Update `teammates/_base/fleet-worker.md`, `teammates/_base/codex-execpolicy.md`, `teammates/ticket-writer.md`, and `docs/specs/ticket-format.md`.
4. Run `HORCH_BLESS=1 cargo test -p horch-core --test baseline_oracles` to update affected launch oracles.
5. Run the Check command once.

## Out of scope

- `teammates/_base/fleet-orchestrator.md` (not modified by D10; also touched by PR 467).
- T-29 files (`crates/ui-prop-tester/tests/browser_driver.rs`, `crates/ui-prop-tester/tests/support/mod.rs`) and Ticket `01` of `shared-chrome-later`.
- All `horch browser` Rust implementation, `ui-prop-tester` product code, skill scripts, teammate MCP entries, reference snippets, and `CHANGELOG.md` / `docs/architecture.md` (`docs/tickets/shared-chrome/MAP.md` tickets `01`–`16`).

## Done when

The Check passes with 0 real Chrome processes, confirming the worker briefing rules, Codex execpolicy rules, `ticket-format.md` / `ticket-writer.md` updates, golden prompt pins, and blessed launch oracles.
