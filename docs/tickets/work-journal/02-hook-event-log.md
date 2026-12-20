# 02: Store hook events in a private monthly log

<!-- horch-ticket: 1 -->
**Persona:** primary `backend-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `cargo test -p horch-core --test all -- telemetry_hooks:: architecture_doc::`
**Skills:** `tdd`
**Own:** `crates/horch-core/src/telemetry/hooks.rs`, `crates/horch-core/src/telemetry/mod.rs`, `crates/horch-core/src/telemetry/AGENTS.md`, `crates/horch-core/tests/telemetry_hooks.rs`, `crates/horch-core/tests/all.rs`, `docs/architecture.md`, `docs/adr/`, `GLOSSARY.md`

Spec: `docs/specs/work-journal.md` (Implementation Decision 2, Testing Decisions item 1, Further Notes).

## Goal

A new module `horch_core::telemetry::hooks` holds the hook event type, the allowlisted parsers
of each harness payload, the stable `event_id`, the append of 1 line to
`<state root>/telemetry/hooks-YYYY-MM.jsonl`, the reader of month files with dedupe by
`event_id`, and the 400-day prune. It opens no SQLite, takes no lock and starts no process.

## Steps

1. Write `crates/horch-core/tests/telemetry_hooks.rs` first and register it in
   `crates/horch-core/tests/all.rs`.
2. Define the record with exactly the allowlisted fields of Decision 2: `event_id`, `ts`,
   `harness`, `session_id`, `kind`, `project`, `model`, `tool_name` (clipped to 80 chars),
   `tool_error` (serialized only when `true`), `prompt_preview`, `record_id`, `worker_id`, `role`.
3. Parse each harness payload with its own allowlisted deserializer: Claude and Codex snake_case,
   Antigravity camelCase (`conversationId`, `toolCall.name`, `PreInvocation` kept only when
   `invocationNum == 0`, reading `lastUserInput`), and the pi extension JSON (`session_shutdown`
   with `reason == "reload"` is dropped). Every other field is discarded.
4. Clean `prompt_preview`: collapse whitespace to 1 line, strip control characters, clip to 200
   Unicode scalar values. Canonicalize `project` with the task ledger rules when the path
   exists, else keep the cleaned raw path.
5. Derive `event_id` as the 24-char lowercase hex prefix of a SHA-256, from the inputs Decision 2
   names. Add the short counter only on a same-millisecond collision.
6. Append with 1 `write_all` in append mode. Create the file `0600` with the existing private-file
   helper. Refuse a line of 4096 bytes or more.
7. Read month files that overlap a UTC range, skip broken lines, and dedupe by `event_id`.
   Prune each month file whose last day is older than `now - 400 days` (`HOOK_RETENTION_DAYS`).
8. Tests: unknown fields (an email, an account id, a token, tool input, tool output) never reach
   disk; mode `0600`; every line under 4096 bytes; a re-read and a duplicate delivery add 0
   records; 8 threads that append at once leave only intact lines; prune at 400 days.
9. Docs:
   - Add `hooks` to the `telemetry` row and a `hooks-YYYY-MM.jsonl` line to the state table of
     `docs/architecture.md`.
   - Add `hooks.rs` to `crates/horch-core/src/telemetry/AGENTS.md`.
   - Add the term **Hook event** to the Telemetry section of `GLOSSARY.md`, as Further Notes words it.
   - Write the ADR "Hook logs and journal summaries are bounded local stores separate from the
     TEL-11 token and quota files" in `docs/adr/` with the next free number, and add its line to
     `docs/adr/README.md`.

## Done when

The Check passes. No token-telemetry or quota file (`events-*`, `invocations-*`, `quota*`,
`snapshot.json`) can receive a `prompt_preview`.
