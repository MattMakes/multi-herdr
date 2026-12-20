# 08: Wire horch hooks into spawned Claude, Codex and pi workers

<!-- horch-ticket: 1 -->
**Persona:** primary `opus`, fallback `backend-developer` · **Parallel:** yes
**Kind:** feature
**Review:** full
**Check:** `cargo test -p horch-core --lib -- harness:: && cargo test -p horch-core --test all -- harness:: harness_defaults:: baseline_oracles:: golden_prompts:: arch_scan::`
**Skills:** `tdd`
**Own:** `crates/horch-core/src/harness/claude.rs`, `crates/horch-core/src/harness/codex.rs`, `crates/horch-core/src/harness/pi.rs`, `crates/horch-core/src/harness/AGENTS.md`, `crates/horch-core/tests/oracles/`, `crates/horch-core/tests/golden/`, `docs/adr/`

Spec: `docs/specs/work-journal.md` (Implementation Decisions 1 and 4 "Spawned worker launch wiring", Open Question 2, Testing Decisions item 5).

## Goal

Every spawned worker on Claude, Codex (Unix) and pi reports hook events with no opt-in and no
worker action. OpenCode, Prime and Antigravity launch as before.

## Steps

1. Write the tests first, in the `#[cfg(test)]` modules of the 3 adapter files.
2. Claude: merge the horch hook entries of ticket 06 into the single per-launch `--settings`
   overlay (ADR 0016). Merge with inline teammate settings, and read and merge a settings file.
   Pass `--record-id`, `--worker-id`, `--role` and `--state-dir` in each hook command.
3. Codex on Unix: write the hook entries into `<private CODEX_HOME>/hooks.json`. Leave
   `~/.codex/hooks.json` out of the symlink pass, and merge it in when `inherit_plugins` is true.
   Add `--dangerously-bypass-hook-trust`. Windows Codex workers stay without hooks (ADR 0028).
4. pi: write `<state root>/pi/extensions/horch-journal-<hex>.ts` (mode `0600`, content-hashed like
   the compaction extension) and pass a 2nd `--extension <path>` after `--no-extensions`.
5. Antigravity gets no launch change (Open Question 2, Option A).
6. The launch oracles change on purpose. Run the oracle tests with `HORCH_BLESS=1` once, read
   each changed file, and commit only the hook changes.
7. Tests: the Claude `--settings` JSON holds the hook entries and the teammate settings; the
   Codex private home holds `hooks.json` and argv holds `--dangerously-bypass-hook-trust`; pi argv
   holds 2 `--extension` paths in order; OpenCode and Prime argv do not change.
8. Docs: write an ADR that supersedes ADR 0038 ("pi workers load the horch compaction and journal
   extensions") in `docs/adr/` with the next free number. Mark ADR 0038 superseded and update
   both lines in `docs/adr/README.md`. Update the launch rules in
   `crates/horch-core/src/harness/AGENTS.md`.

## Done when

The Check passes. The only oracle changes are the hook entries and flags.
