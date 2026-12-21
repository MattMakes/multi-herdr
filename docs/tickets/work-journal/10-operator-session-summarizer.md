# 10: Summarize ended operator sessions in the background

<!-- horch-ticket: 1 -->
**Persona:** primary `opus`, fallback `backend-developer` · **Parallel:** yes
**Kind:** feature
**Review:** full
**Check:** `cargo test -p horch-core --lib -- telemetry::summarize:: && cargo test -p horch-core --test all -- telemetry_collect:: arch_scan:: architecture_doc:: && cargo test -p horch-e2e --test all -- journal_summary::`
**Skills:** `tdd`
**Own:** `crates/horch-core/src/telemetry/summarize.rs`, `crates/horch-core/src/telemetry/mod.rs`, `crates/horch-core/src/telemetry/collect.rs`, `crates/horch-core/src/telemetry/AGENTS.md`, `crates/horch-core/tests/telemetry_collect.rs`, `crates/horch/src/cmd/telemetry/collector.rs`, `crates/horch-e2e/src/bin/fake-claude.rs`, `crates/horch-e2e/tests/journal_summary.rs`, `crates/horch-e2e/tests/all.rs`, `docs/architecture.md`, `docs/adr/`

Spec: `docs/specs/work-journal.md` (Implementation Decision 6, Testing Decisions item 3).

## Goal

The collector gives each ended operator session a 1-line summary from `claude --model haiku` on
the operator's subscription login. The call runs on 1 background thread, never in a hook. A
failure is recorded once, and the journal then shows the first prompt.

## Steps

1. Write the tests first: the `#[cfg(test)]` module of `summarize.rs`, `telemetry_collect.rs`,
   and `crates/horch-e2e/tests/journal_summary.rs` registered in `crates/horch-e2e/tests/all.rs`.
2. Add `pub mod summarize` to `telemetry/mod.rs`. Start 1 summarizer thread from the collector
   with a bounded channel. At most 1 child runs at a time. A tick never waits for it.
3. Each tick, queue operator sessions that ended in the last 7 days and have no line in the
   summary store of ticket 04, newest first.
4. Build the child:
   - Binary: `claude_bin()` of `RuntimeContext`.
   - Environment: call `runtime::process::scrub_child_env`. It removes `ANTHROPIC_API_KEY`.
     Set `HORCH_HOOK_SKIP=1`.
   - Args: `-p`, `--model haiku`, `--setting-sources ""`, `--tools ""`, and
     `--no-session-persistence` when the binary supports it.
   - Working dir: an empty temp dir.
   - Timeout: 30 s. Kill the child at the timeout.
5. Input: a digest of at most 8 KiB from the transcript of `(harness, session_id)` with the
   existing transcript readers: first prompt, later prompts, tool names, final answer. When no
   transcript exists, use the hook `prompt_preview` values and tool names.
6. Output: 1 plain line of at most 160 chars with no control character. Append `status: "ok"`.
   On any failure append `status: "failed"`, and never retry that session.
7. Notify the `Wake` hub after each write.
8. Add a summary mode to `fake-claude.rs`: it fails when `ANTHROPIC_API_KEY` is set, prints a
   fixed line, and can exit non-zero or sleep past the timeout on request.
9. Tests:
   - A `mut_09_*` test in `summarize.rs` proves that the child has no `ANTHROPIC_API_KEY`.
   - The e2e test proves the argv and `HORCH_HOOK_SKIP=1`, the `0600` summary file, and that the
     journal serves the summary.
   - A non-zero exit and a timeout give 1 `failed` line, no retry on the next tick, and the
     first-prompt fallback.
10. Docs:
    - Add `summarize` to the `telemetry` row and `journal-summaries-YYYY-MM.jsonl` to the state
      table of `docs/architecture.md`.
    - Add `summarize.rs` to `crates/horch-core/src/telemetry/AGENTS.md`.
    - Write the ADR "Ended operator sessions get a background model-written summary" in
      `docs/adr/` with the next free number, and add its line to `docs/adr/README.md`.

## Done when

The Check passes. No code path sets or passes `ANTHROPIC_API_KEY`.
