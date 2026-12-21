# 03: Add the fail-open `horch hook` command

<!-- horch-ticket: 1 -->
**Persona:** primary `backend-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `cargo test -p horch --test all -- hook_cli:: && cargo test -p horch-core --test all -- architecture_doc:: arch_scan::`
**Skills:** `tdd`
**Own:** `crates/horch/src/cmd/hook.rs`, `crates/horch/src/cmd/mod.rs`, `crates/horch/src/main.rs`, `crates/horch/tests/hook_cli.rs`, `crates/horch/tests/all.rs`, `docs/architecture.md`, `docs/adr/`

Spec: `docs/specs/work-journal.md` (Implementation Decision 3, Testing Decisions item 1).

## Goal

A harness hook runs `horch hook --harness <h>`. The command reads at most 256 KiB of stdin,
appends 1 hook event through `horch_core::telemetry::hooks`, writes the no-op stdout of the
harness, and exits `0` within 500 ms in every case.

## Steps

1. Write `crates/horch/tests/hook_cli.rs` first and register it in `crates/horch/tests/all.rs`.
   Run the real `horch` binary in a temp dir with `HORCH_NOW` pinned.
2. Add `crates/horch/src/cmd/hook.rs` and the hidden subcommand
   `horch hook --harness <claude|codex|antigravity|pi> [--event <kind>] [--record-id <id>]
   [--worker-id <id>] [--role <role>] [--state-dir <path>]` in `main.rs` and `cmd/mod.rs`.
3. When `RuntimeContext` has the hook skip flag (ticket 01), write the no-op stdout and exit `0`
   before stdin is read.
4. Take the correlation hints from the flags first, then from `HORCH_RECORD_ID`,
   `HORCH_WORKER_ID` and `HORCH_ROLE` through `RuntimeContext`.
5. On any failure, write the no-op stdout and exit `0`: `{}` for an Antigravity event that is not
   `Stop`, `{"decision":"allow"}` for Antigravity `Stop`, nothing for Claude, Codex and pi.
6. Never open SQLite, contact `herdr`, take a `DirLock`, start a child process or use the network.
7. Tests: exit `0` under 500 ms when `HORCH_STATE_DIR` is missing, is a regular file, or is mode
   `0500`; when stdin is empty or not JSON; when `session_id` is missing. `HORCH_HOOK_SKIP=1`
   writes no file. A valid payload of each harness writes 1 line. The Antigravity stdout parses
   as JSON.
8. Docs:
   - Add the `hook.rs` row to the CLI table of `docs/architecture.md`.
   - Write the ADR "Live work detail comes from harness hooks, never from native OTel export" in
     `docs/adr/` with the next free number, and add its line to `docs/adr/README.md`.

## Done when

The Check passes. A broken state root never makes `horch hook` exit with a code other than `0`.
