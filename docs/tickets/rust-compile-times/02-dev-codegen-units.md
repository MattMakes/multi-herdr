# 02: Set dev codegen-units to 16

<!-- horch-ticket: 1 -->
**Persona:** primary `sonnet`, fallback `rust-developer` · **Parallel:** yes
**Kind:** quality
**Review:** none
**Check:** `cargo test --workspace --locked && cargo clippy --workspace --all-targets --locked -- -D warnings`
**Own:** `Cargo.toml`

Research: `docs/research/rust-compile-times.md`, candidate C2 and proposed ticket T-A.

## Goal

An edit in `horch-core` rebuilds the test binaries faster. `[profile.dev]` sets `codegen-units = 16`.

## Steps

1. Run `uptime`. Then measure the baseline 3 times. Each time, add 1 blank line inside a function body in `crates/horch-core/src/heartbeat.rs`, then time `cargo test --workspace --no-run --locked`. Remove the blank line after the 3 runs.
2. Add this block to the root `Cargo.toml`, before `[profile.release]`:
   ```toml
   [profile.dev]
   codegen-units = 16
   ```
3. Repeat the 3 timed runs of step 1. Record load and wall time for each.
4. Do not change any other profile key. Do not add `[profile.test]`. It inherits `[profile.dev]`.
5. Put the before and after numbers in your DONE message.

## Done when

The Check passes. The 3 incremental test builds after the change are each under 10 s, or you report the measured numbers and the load if they are not. Only the root `Cargo.toml` changed.
