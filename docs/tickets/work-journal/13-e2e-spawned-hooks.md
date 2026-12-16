# 13: Test hook wiring of spawned workers end to end

<!-- horch-ticket: 1 -->
**Persona:** primary `backend-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `cargo test -p horch-e2e --test all -- journal_launch:: skills_exposure::`
**Skills:** `tdd`
**Own:** `crates/horch-e2e/tests/journal_launch.rs`, `crates/horch-e2e/tests/all.rs`, `crates/horch-e2e/src/bin/fake-claude.rs`, `crates/horch-e2e/src/bin/fake-codex.rs`, `crates/horch-e2e/src/bin/fake-pi.rs`

Spec: `docs/specs/work-journal.md` (Test Seams item 4, Testing Decisions item 5, User Stories 21 to 23 and 50).

## Goal

Real `horch spawn` runs with fake harnesses prove that Claude, Codex and pi workers launch with
horch hooks, that a fake hook call lands in the journal, and that OpenCode, Prime and
Antigravity workers still appear from the task ledger.

## Steps

1. Write `crates/horch-e2e/tests/journal_launch.rs` and register it in
   `crates/horch-e2e/tests/all.rs`.
2. Let `fake-claude`, `fake-codex` and `fake-pi` run the horch hook command they were given
   (Claude from `--settings`, Codex from `CODEX_HOME/hooks.json`, pi from the journal
   `--extension` path) with a fixed payload, when a test asks for it.
3. Tests:
   - Each of the 3 workers launches with its hook wiring of ticket 08, with no opt-in.
   - The fake hook call writes 1 line to `hooks-YYYY-MM.jsonl` with the worker's `record_id`.
   - `horch journal --json` then shows the task in flight with `last_tool_name`.
   - OpenCode, Prime and Antigravity workers launch and show in the journal with `-` for the
     hook fields.

## Done when

The Check passes with no network and no real harness binary.
