# 13: Add `horch browser mcp` restart detection and `initialize` handshake replay

<!-- horch-ticket: 1 -->
**Persona:** primary `rust-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** full
**Check:** `cargo test -p horch --test browser_mcp`
**Skills:** `tdd`, `rust-testing`, `api-contracts`
**Own:** `crates/horch-core/src/browser/mcp.rs`, `crates/horch/tests/browser_mcp.rs`
**Do not touch:** `crates/horch-core/src/browser/mod.rs`, `crates/horch-core/src/browser/endpoint.rs`, `crates/horch-core/src/harness/`, `teammates/`, `crates/ui-prop-tester/`, `skills/`, `crates/horch-core/tests/golden_prompts.rs`, `docs/specs/ticket-format.md`

Spec: `docs/specs/shared-chrome.md` (D7 behavior when Chrome restarts, User Story 30; Test Seam 2).

## Goal

Make `horch browser mcp` transparently recover whenever the shared Chrome stops or restarts on a new ephemeral port mid-session, by restarting the underlying MCP child against the fresh endpoint and replaying the client's `initialize` and `notifications/initialized` handshake before forwarding the next `tools/call`.

## Requirements

- **Handshake recording (D7)**:
  - Record the client's incoming `initialize` JSON-RPC request frame (preserving protocol version, capabilities, and client info) and `notifications/initialized` notification frame as they pass through on startup.
- **Pre-call liveness and endpoint-change check**:
  - Before forwarding each `tools/call` request, verify that:
    1. the child's pinned `<ws_url>` still matches the live shared Chrome (`DevToolsActivePort` + `/json/version`), and
    2. the child MCP process is still alive.
- **Transparent restart and handshake replay**:
  - When Chrome has stopped (idle timeout or crash) or restarted on a new port, or the child MCP server exited:
    1. Call the browser endpoint lifecycle (`horch browser endpoint` core service) to ensure shared Chrome is running and obtain the fresh `<ws_url>`.
    2. Terminate the stale child MCP process cleanly (bounded wait, then kill).
    3. Spawn a new child MCP process pinned to the fresh `<ws_url>` (preserving the `playwright` or `chrome-devtools` isolation flags).
    4. Replay the saved `initialize` request to the new child, read and consume its matching JSON-RPC response (without forwarding a duplicate `initialize` response to the parent client), and replay `notifications/initialized` if one was recorded.
    5. Forward the incoming `tools/call` request to the new child and stream its response back to the parent client.
- **Observability and failure handling**:
  - Ensure any protocol/timeout failure during replay returns a well-formed JSON-RPC error response for the pending `tools/call` id instead of deadlocking or corrupting stdio framing.
  - Preserve clean child termination on parent stdin EOF without stopping the shared Chrome.
- **Zero comments**: Follow ADR 0004. Keep product code changes under ~400 lines.

## Test seam

Uses Test Seam 2 (fake child MCP server script in `crates/horch/tests/browser_mcp.rs` over real stdio pipes against two mock loopback HTTP `/json/version` servers simulating a Chrome port change and child death, with 0 real Chromes and 0 network calls).

## Steps

1. Write failing tests first in `crates/horch/tests/browser_mcp.rs` covering:
   - Normal `initialize` -> `notifications/initialized` -> `tools/call` succeeds against endpoint A.
   - Rotating `DevToolsActivePort` to a second mock `/json/version` server on endpoint B causes the next `tools/call` to terminate child 1, spawn child 2 with endpoint B, replay `initialize` (without duplicating its response to the parent) and `notifications/initialized`, and return child 2's response to the `tools/call`.
   - Killing child 1 between calls triggers the same transparent restart + `initialize` replay on the next `tools/call`.
   - A child that fails to answer the replayed `initialize` produces a clean JSON-RPC error for the pending `tools/call` id instead of hanging.
2. Implement handshake recording, pre-`tools/call` endpoint/liveness checks, child restart, and `initialize` + `notifications/initialized` replay in `crates/horch-core/src/browser/mcp.rs`.
3. Run the Check command once.

## Out of scope

- Initial `horch browser mcp` CLI wiring and `harness/claude.rs` `horch_exe` resolution (Ticket 12).
- Teammate `.md` files, `launch.rs`, and baseline launch oracles (Ticket 14).
- Reference snippets (Ticket 15), `CHANGELOG.md` / `docs/architecture.md` (Ticket 16).
- `ui-prop-tester` crates (Tickets 02, 04, 05) and T-29 files (`crates/ui-prop-tester/tests/browser_driver.rs`, `crates/ui-prop-tester/tests/support/mod.rs`).
- PR 467 files (`crates/horch-core/tests/golden_prompts.rs`, `teammates/_base/fleet-orchestrator.md`, `teammates/_base/fleet-worker.md`, `docs/specs/ticket-format.md`).

## Done when

The Check passes with 0 real Chrome processes and 0 network calls, proving transparent Chrome-restart detection, child replacement, and `initialize` replay under full review.
