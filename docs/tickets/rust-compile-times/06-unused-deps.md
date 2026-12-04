# 06: Remove unused dependencies

<!-- horch-ticket: 1 -->
**Persona:** primary `sonnet`, fallback `rust-developer` · **Parallel:** yes
**Kind:** quality
**Review:** none
**Check:** `cargo test --workspace --locked && cargo clippy --workspace --all-targets --locked -- -D warnings`
**Own:** `crates/ui-prop-tester/Cargo.toml`, `crates/herdr-install/Cargo.toml`, `crates/horch-e2e/Cargo.toml`, `Cargo.lock`
**Do not touch:** `crates/horch-e2e/tests/`

Research: `docs/research/rust-compile-times.md`, candidate C15 and proposed ticket T-E.

## Goal

The workspace does not declare dependencies or features that the code does not use.

## Steps

1. Confirm each item by search before you delete it. Run `grep -rn "anyhow" crates/ui-prop-tester/src crates/horch-e2e/tests crates/horch-e2e/src`. Run `grep -rn "json" crates/herdr-install/src` and look for `ureq` JSON calls such as `read_json` or `send_json`.
2. If a grep shows a use, keep that item and name it in the DONE message.
3. Delete `anyhow.workspace = true` from `[dependencies]` of `crates/ui-prop-tester/Cargo.toml`.
4. Delete `anyhow.workspace = true` from `[dev-dependencies]` of `crates/horch-e2e/Cargo.toml`. Change nothing else in that file.
5. In `crates/herdr-install/Cargo.toml`, change the `ureq` features to `["rustls"]`.
6. Run `cargo build --workspace` once without `--locked`, so `Cargo.lock` updates. Commit the `Cargo.lock` change.

## Done when

The Check passes. The diff touches only the 4 Own files.
