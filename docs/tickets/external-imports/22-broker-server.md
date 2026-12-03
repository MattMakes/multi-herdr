# 22: Broker socket server, pane lifecycle and launch settings

<!-- horch-ticket: 1 -->
**Persona:** primary `opus-hardening`, fallback `codex-sol` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `./scripts/phase-gate.sh && python3 -I skills/design-system/scripts/test_palette.py`
**Own:** `crates/horch-core/src/execution/lifecycle.rs`, `crates/horch-core/src/harness/launch.rs`, `crates/horch-core/src/harness/claude.rs`, `crates/horch-core/src/messaging/report.rs`

Design: `docs/security/sandboxed-pane-horch-access.md`, section "Broker design (O1)"

## Goal

The unsandboxed parent of a sandboxed ledger worker with `horch_access: full` serves the broker on a private socket, and the Claude launch settings open only that socket and no longer make the git common directory writable.

## Context

- The operator approved the build of the O1 broker on 2026-11-30 and ordered the full implementation.
- The design section is the contract: socket contract, requests, validation, git execution rules, threat model, files that change, test seams. Read all of it before you write code. Where this ticket and the design differ, the design wins; report the difference in the DONE summary.
- The broker is built in 4 tickets in sequence: 21 (hardened git runner and pure request handler), 22 (socket server, pane lifecycle, launch settings), 23 (CLI client mode, `horch ledger commit`, worker prompt), 24 (agy, spooled messages, live check, document). This is ticket 22; it starts after 21.
- Ticket 21 landed `broker::handle`, the executor and the hardened runner. Read its DONE summary: `horch ledger show T-<n>` for the task of ticket 21 (find it with `horch ledger status`).
- This run changed `harness/claude.rs` (T-9) and `cmd/spawn.rs` (T-13). Keep those behaviours.

## Steps

1. Socket server in `messaging/broker.rs`: path `<broker root>/<record id>.sock`, broker root `~/.local/state/horch-broker` (sibling of the state root, with the same override rule as the state root for tests), folder mode 0700, socket mode 0600, 1 JSON line per connection, read timeout 10 s, 1 request at a time. Share the server loop with `messaging/report.rs`. Tests: modes, removal after the agent exits.
2. `execution/lifecycle.rs`: start the broker before the agent starts, only when the 3 conditions of "Who gets a broker" are true; stop it and remove the socket when the agent exits.
3. `harness/launch.rs`: `LaunchEnv::broker_socket`; the agent gets `HORCH_BROKER_SOCKET`.
4. `harness/claude.rs`: with a broker, `allowUnixSockets` gains only the broker path, and `allowWrite` has `.worktrees` but not the git common directory. Without a broker, the settings do not change. Tests for both.
5. A test connects to a served socket in a temporary state and gets a reply for a valid and for a refused request.
6. Run the Check line.

## Constraints

- The parent never runs code from a worktree. The agent never runs code outside its sandbox.
- No agent text becomes a git option. Paths go after `--`.
- Write each test before the code it tests.
- No new crate dependency unless `scripts/check-deps.sh` already allows it.
- Never read, print or use `ANTHROPIC_API_KEY`. No attribution lines in commits.
- Write no code comments (ADR 0004, `scripts/comments/comment_lint.py`).
- If a rebase at the land step has a conflict in an oracle or golden file, take the version of the base, then write the oracles again with `HORCH_BLESS=1` and read the diff.

## Done when

- The Check passes.
- On a non-Unix target the code compiles and no broker starts (the Windows build is in CI).
- The DONE summary lists each test seam of the design that this ticket covers, with test names, and each gotcha for the next broker ticket.

## Report

Run `horch ledger finish`, then `horch ledger done`.
