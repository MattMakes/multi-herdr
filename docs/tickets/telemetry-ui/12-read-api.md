# 12: Serve the read API over the query engine

<!-- horch-ticket: 1 -->
**Persona:** primary `rust-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Skills:** `tdd`, `api-contracts`
**Own:** `crates/horch/src/cmd/telemetry/server/api.rs`
**Do not touch:** `crates/horch/src/cmd/telemetry/server.rs`, `crates/horch/src/cmd/telemetry/collector.rs`, `crates/horch/ui/`

Spec: `docs/specs/telemetry-ui.md` (sections 5.2 to 5.4, 6.3 `/api/series`,
`/api/breakdown`, `/api/invocations`, `/api/sessions`, `/api/session/<id>` and
`/api/quota/history`).

## Goal

The 6 read routes return the exact JSON of section 6.3 from the shared state.

## Steps

1. Parse the query string: percent decoding, repeated and comma-separated
   `filter`, defaults, and limits. A bad value gives `400` with a message that
   names it.
2. Call the pure query functions under a read lock. Read older invocation or
   quota history month files from disk only when the range needs them, and do
   not hold the lock during that read.
3. For `/api/session/<id>`, read the turns, the current context
   (`telemetry::context::read_current`, `compaction::window`) and the task.
   An unreadable transcript gives `current_tokens: null`, not an error.
4. Return only the fields of the spec. No prompt text, transcript text, email
   or account id may leave the server (TEL-11).

## Done when

- Unit tests with a real listener compare each route with its section 6.3
  example, and cover `400`, `404` and an empty store.
- `cargo test --workspace --locked` and
  `cargo clippy --workspace --bins --release --locked -- -D warnings` pass.
