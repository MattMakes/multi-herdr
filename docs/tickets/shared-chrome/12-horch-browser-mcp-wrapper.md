# 12: Add `horch browser mcp` startup wrapper and Claude harness `horch_exe` resolution

<!-- horch-ticket: 1 -->
**Persona:** primary `rust-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `cargo test -p horch --test browser_mcp && cargo test -p horch-core -- harness::claude`
**Skills:** `tdd`, `rust-testing`, `api-contracts`
**Own:** `crates/horch-core/src/browser/mcp.rs`, `crates/horch-core/src/browser/mod.rs`, `crates/horch-core/src/runtime/context.rs`, `crates/horch-core/src/harness/claude.rs`, `crates/horch/src/main.rs`, `crates/horch/src/cmd/browser.rs`, `crates/horch/tests/browser_mcp.rs`
**Do not touch:** `teammates/`, `crates/horch-core/src/harness/launch.rs`, `crates/horch-core/tests/oracles/`, `crates/ui-prop-tester/`, `skills/`, `crates/horch-core/tests/golden_prompts.rs`, `docs/specs/ticket-format.md`

Spec: `docs/specs/shared-chrome.md` (D7 `horch browser mcp` startup and `horch_exe` resolution, User Stories 28–29; Test Seams 1–2).

## Goal

Add the `horch browser mcp <server>` stdio wrapper that resolves the live shared Chrome WebSocket URL at startup, launches the Playwright or Chrome DevTools MCP server with isolation flags, forwards JSON-RPC frames over stdio, and resolves `"command": "horch"` to `env.horch_exe` in the Claude harness MCP config builder.

## Requirements

- **CLI subcommand (`horch browser mcp <server>`, D7)**:
  - Accept `<server>` values `playwright` and `chrome-devtools`; reject unknown server names with exit code 2.
  - Obtain the live `<ws_url>` from `horch browser endpoint` (through `crates/horch-core/src/browser/`).
  - Spawn the underlying child MCP server with piped stdin/stdout (inheriting/logging stderr):
    - `playwright`: `npx -y @playwright/mcp@latest --cdp-endpoint <ws_url> --isolated`
    - `chrome-devtools`: `npx -y chrome-devtools-mcp@latest --wsEndpoint <ws_url>`
  - Provide a test override hook read in `crates/horch-core/src/runtime/context.rs` (respecting `arc_05_no_ambient_env_in_core`) so tests can substitute a lightweight fake child MCP server command/args without network access or `npx`.
- **Stdio JSON-RPC forwarding and clean EOF teardown**:
  - Forward newline-delimited JSON-RPC messages between parent stdio and the child MCP server cleanly (structured so Ticket 13 can layer restart detection and `initialize` replay cleanly on top).
  - When parent stdin reaches EOF (worker pane closes), terminate the child MCP server cleanly without stopping the shared Chrome.
- **Claude harness `horch_exe` resolution (`crates/horch-core/src/harness/claude.rs`)**:
  - In `mcp_servers_config`, when a declared teammate MCP server has `"command": "horch"`, replace `"command"` with `env.horch_exe` (matching how the `horch` channel server is wired) so test runs and non-`PATH` installations invoke the exact `horch` binary.
- **Zero comments**: Follow ADR 0004. Keep product code changes under ~400 lines.

## Test seam

Uses Test Seam 2 (a lightweight fake child MCP server script run over real stdio pipes against a mock loopback Chrome endpoint with 0 real Chromes and 0 network calls) and existing `harness::claude` unit tests.

## Steps

1. Write failing tests first:
   - In `crates/horch/tests/browser_mcp.rs`: test unknown `<server>` exits with code 2; test `playwright` spawns the fake child with `--cdp-endpoint <ws_url> --isolated`; test `chrome-devtools` spawns the fake child with `--wsEndpoint <ws_url>`; test `initialize`, `tools/list`, and `tools/call` JSON-RPC forwarding; test stdin EOF terminates the child cleanly without stopping the mock shared Chrome.
   - In `crates/horch-core/src/harness/claude.rs` unit tests: test that `"command": "horch"` in `teammate.mcp_servers` resolves to `env.horch_exe` while other commands (such as `npx`) remain untouched.
2. Add the test child command override plumbing in `crates/horch-core/src/runtime/context.rs`.
3. Implement `crates/horch-core/src/browser/mcp.rs`, wire `horch browser mcp` in `crates/horch-core/src/browser/mod.rs`, `crates/horch/src/main.rs`, and `crates/horch/src/cmd/browser.rs`, and update `mcp_servers_config` in `crates/horch-core/src/harness/claude.rs`.
4. Run the Check command once and verify `scripts/check-deps.sh` passes.

## Out of scope

- Transparent Chrome-restart detection and `initialize` / `notifications/initialized` handshake replay (Ticket 13).
- Updating the 6 teammate `.md` files, `launch.rs` assertions, and baseline launch oracles (Ticket 14).
- Reference snippets (Ticket 15), `CHANGELOG.md` / `docs/architecture.md` section (Ticket 16).
- `ui-prop-tester` crates (Tickets 02, 04, 05) and T-29 files (`crates/ui-prop-tester/tests/browser_driver.rs`, `crates/ui-prop-tester/tests/support/mod.rs`).
- PR 467 files (`crates/horch-core/tests/golden_prompts.rs`, `teammates/_base/fleet-orchestrator.md`, `teammates/_base/fleet-worker.md`, `docs/specs/ticket-format.md`).

## Done when

The Check passes with 0 real Chrome processes and 0 network calls, proving both server launch shapes, stdio forwarding, clean EOF shutdown, and Claude harness `horch_exe` resolution.
