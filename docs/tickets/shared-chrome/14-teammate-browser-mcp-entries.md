# 14: Route the 9 teammate browser MCP entries through `horch browser mcp`

<!-- horch-ticket: 1 -->
**Persona:** primary `sonnet-feature`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** none
**Check:** `cargo test -p horch-core --test baseline_oracles && cargo test -p horch-core -- declared_mcp_servers`
**Skills:** `tdd`
**Own:** `teammates/design-critic.md`, `teammates/design-system-engineer.md`, `teammates/frontend-developer.md`, `teammates/landing-page-builder.md`, `teammates/motion-engineer.md`, `teammates/qa-engineer.md`, `crates/horch-core/src/harness/launch.rs`, `crates/horch-core/tests/oracles/launch/frontend-developer.json`, `crates/horch-core/tests/oracles/launch/qa-engineer.json`
**Do not touch:** `teammates/_base/`, `teammates/ticket-writer.md`, `crates/horch-core/tests/golden_prompts.rs`, `crates/horch-core/src/browser/`, `crates/ui-prop-tester/`, `skills/`, `docs/specs/ticket-format.md`

Spec: `docs/specs/shared-chrome.md` (D7 teammate declarations and `isolatedContext` guidance, User Stories 28–29; Test Seam 3; Further Notes — Baseline Oracle Updates).

## Goal

Update all 6 Playwright MCP entries and all 3 Chrome DevTools MCP entries across the 6 browser teammates to launch through `horch browser mcp`, instruct Chrome DevTools teammates to pass `isolatedContext` set to their role, and bless the affected launch baseline oracles.

## Requirements

- **6 Playwright MCP entries**: Update `mcp_servers.playwright` in `teammates/design-critic.md`, `teammates/design-system-engineer.md`, `teammates/frontend-developer.md`, `teammates/landing-page-builder.md`, `teammates/motion-engineer.md`, and `teammates/qa-engineer.md` to:
  `{"type":"stdio","command":"horch","args":["browser","mcp","playwright"]}`
- **3 Chrome DevTools MCP entries and `isolatedContext` guidance**: Update `mcp_servers.chrome-devtools` in `teammates/frontend-developer.md`, `teammates/landing-page-builder.md`, and `teammates/motion-engineer.md` to:
  `{"type":"stdio","command":"horch","args":["browser","mcp","chrome-devtools"]}`
  Add explicit guidance in the body of those 3 teammate prompts requiring `isolatedContext` set to the worker's role whenever opening pages with `chrome-devtools` MCP.
- **Launch unit test and baseline oracle updates (Test Seam 3)**:
  - Extend `declared_mcp_servers_are_strict_and_complete` (or add a companion test in `crates/horch-core/src/harness/launch.rs`) verifying all 6 Playwright entries and all 3 Chrome DevTools entries route through `horch_exe` with `["browser", "mcp", "playwright"]` / `["browser", "mcp", "chrome-devtools"]` and that the 3 Chrome DevTools teammate prompts mention `isolatedContext`.
  - Bless the affected launch oracles (`crates/horch-core/tests/oracles/launch/frontend-developer.json` and `crates/horch-core/tests/oracles/launch/qa-engineer.json`) with `HORCH_BLESS=1 cargo test -p horch-core --test baseline_oracles`, confirming no other oracle file changes.
- **Zero comments**: Follow ADR 0004 in Rust test edits. Keep changes under ~400 lines.

## Test seam

Uses Test Seam 3 (`declared_mcp_servers_are_strict_and_complete` in `crates/horch-core/src/harness/launch.rs` and `crates/horch-core/tests/baseline_oracles.rs`). All tests run with 0 real Chrome processes.

## Steps

1. Write the failing test assertion first in `crates/horch-core/src/harness/launch.rs` checking all 6 Playwright entries, all 3 Chrome DevTools entries, `horch_exe` command resolution, and `isolatedContext` in the 3 Chrome DevTools teammate bodies.
2. Update the 6 teammate `.md` files (`design-critic`, `design-system-engineer`, `frontend-developer`, `landing-page-builder`, `motion-engineer`, `qa-engineer`).
3. Run `HORCH_BLESS=1 cargo test -p horch-core --test baseline_oracles` and verify only `frontend-developer.json` and `qa-engineer.json` changed.
4. Run the Check command once.

## Out of scope

- `horch browser mcp` wrapper and restart behavior (Tickets 12–13).
- Base briefings, Codex execpolicy, `ticket-writer.md`, `ticket-format.md`, and `golden_prompts.rs` (PR 467 files: `crates/horch-core/tests/golden_prompts.rs`, `teammates/_base/fleet-orchestrator.md`, `teammates/_base/fleet-worker.md`, `docs/specs/ticket-format.md`, deferred to `shared-chrome-later`).
- Reference snippets (Ticket 15), `CHANGELOG.md` and `docs/architecture.md` (Ticket 16).
- `ui-prop-tester` crates (Tickets 02, 04, 05) and T-29 files (`crates/ui-prop-tester/tests/browser_driver.rs`, `crates/ui-prop-tester/tests/support/mod.rs`).

## Done when

The Check passes with 0 real Chrome processes, confirming all 9 teammate MCP entries launch through `horch browser mcp`, the 3 Chrome DevTools prompts require `isolatedContext`, and baseline launch oracles match.
