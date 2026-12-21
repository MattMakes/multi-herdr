# 01: Add the local time zone seam, the hook skip flag and the hook capabilities

<!-- horch-ticket: 1 -->
**Persona:** primary `backend-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `cargo test -p horch-core --lib -- runtime::context:: harness::capabilities:: && cargo test -p horch-core --test all -- arch_scan::`
**Skills:** `tdd`
**Own:** `crates/horch-core/src/runtime/context.rs`, `crates/horch-core/src/harness/capabilities.rs`

Spec: `docs/specs/work-journal.md` (Test Seams "New seam", Implementation Decisions 1 and 2, Architectural invariants).

## Goal

`RuntimeContext` carries the local time zone offset and the hook skip flag, read once from the
environment. Each harness states in `Capabilities` whether it takes horch hooks and whether it
reports a session end. Later tickets use these values and never read the environment or match
`HarnessKind` outside `runtime/` and `harness/`.

## Steps

1. Write the tests first, in the `#[cfg(test)]` modules of `context.rs` and `capabilities.rs`.
2. Read `HORCH_TZ_OFFSET` in `RuntimeContext::from_env_with_backend`. The format is `[+-]HH:MM`.
   Store a `chrono::FixedOffset`. When the variable is unset or empty, use the current local
   offset of the host. A malformed value is an error that names `HORCH_TZ_OFFSET`.
3. Read `HORCH_HOOK_SKIP` into a `bool` field of `RuntimeContext`. Only the value `1` sets it.
4. Add 2 fields to `Capabilities`: hook support (`claude`, `codex`, `antigravity`, `pi` yes;
   `opencode`, `prime` no) and session-end support (`antigravity` no, every other hooked
   harness yes). Set them in each harness constant.
5. Test: `MapEnv` with `HORCH_TZ_OFFSET=-07:00` and `+09:00` gives the 2 offsets.
   `+25:00` and `7` give an error. `HORCH_HOOK_SKIP=1` sets the flag, and `0` does not.

## Done when

The Check passes. No file outside `runtime/` reads `HORCH_TZ_OFFSET` or `HORCH_HOOK_SKIP`.
