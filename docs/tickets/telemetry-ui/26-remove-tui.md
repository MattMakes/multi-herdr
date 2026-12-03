# 26: Remove the terminal screen

<!-- horch-ticket: 1 -->
**Persona:** primary `rust-developer`, fallback `opus` · **Parallel:** no
**Kind:** refactor
**Review:** full
**Check:** `cargo test --workspace --locked && cargo clippy --workspace --bins --release --locked -- -D warnings && scripts/check-deps.sh && scripts/check-req-coverage.sh && scripts/verify-telemetry-e2e.sh`
**Skills:** `rust-cargo-workspace`, `tdd`
**Own:** `Cargo.lock`, `crates/horch/Cargo.toml`, `crates/horch/src/main.rs`, `crates/horch/src/cmd/telemetry/`, `crates/horch/tests/golden/`, `crates/horch-core/tests/nfr.rs`, `crates/horch-e2e/tests/scenario.rs`, `crates/horch-e2e/tests/e2e.rs`, `crates/horch-e2e/tests/telemetry_start_handshake.rs`, `crates/horch-e2e/tests/golden/`, `scripts/check-deps.sh`, `scripts/verify-telemetry-e2e.sh`, `scripts/comments/baseline.json`, `docs/specs/telemetry.md`, `docs/adr/0160-the-telemetry-collector-holds-its-lock-for-its-whole-life.md`, `docs/testing-and-gates.md`
**Do not touch:** `crates/horch/ui/`, `docs/specs/telemetry-ui.md`

Spec: `docs/specs/telemetry-ui.md` (sections 4.3 `horch telemetry` row, 8.1,
8.2).

## Goal

`ratatui`, `crossterm`, `view.rs`, `screen.rs` and `horch telemetry render` are
gone, and bare `horch telemetry` runs the collector, the server and a compact
status display.

## Steps

1. Check each row of section 8.1 against the code and
   `ai_docs/designs/telemetry-ui/browser-pass.md`. Stop and send QUESTION: if a
   row fails.
2. Write the status display and the locked-case line of section 4.3. The
   non-TTY output stays quiet except for errors. ADR 0160 still holds: the lock
   lives as long as the process. A signal ends the ticks, the server and the
   SSE threads, and removes `server.json`.
3. Do the 6 steps of section 8.2. Keep `pool_table` and its helpers for
   `horch quota`.
4. Section 8.2 omits 2 facts:
   - the read-only viewer ends, so change `spc_02_viewer_when_locked` in
     `e2e.rs` and the SPC-02 row. Each SPC row that stays needs a test with its
     prefix, because `check-req-coverage.sh` looks for it;
   - `cargo` goldens under `crates/horch/tests/golden/` can serve other tests.
     Delete only a file with no reader.
5. Change ADR 0160 and `docs/testing-and-gates.md`, because both describe the
   screen. Lower the comment baseline with
   `python3 scripts/comments/comment_lint.py check --update-baseline`.
6. Run `grep -rn "ratatui\|crossterm" crates scripts Cargo.toml`: 0 hits.

## Done when

The Check passes, the grep has 0 hits, and bare `horch telemetry` on a scratch
`HORCH_STATE_DIR` shows the URL and ends on Ctrl-C.
