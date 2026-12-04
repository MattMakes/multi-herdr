# 11: Stream snapshots and accept overrides and refresh over HTTP

<!-- horch-ticket: 1 -->
**Persona:** primary `rust-developer`, fallback `opus` · **Parallel:** yes
**Kind:** security
**Review:** full
**Skills:** `tdd`, `api-contracts`
**Own:** `crates/horch/src/cmd/telemetry/server/sse.rs`, `crates/horch/src/cmd/telemetry/server/writes.rs`, `crates/horch/src/cmd/telemetry/collector.rs`, `crates/horch/src/cmd/telemetry/screen.rs`
**Do not touch:** `crates/horch/src/cmd/telemetry/server.rs`, `crates/horch/src/cmd/telemetry/mod.rs`, `crates/horch/ui/`

Spec: `docs/specs/telemetry-ui.md` (sections 4.1, 6.1 SSE threads, 6.3
`GET /api/stream`, `POST /api/quota/override` and `POST /api/refresh`, 9.2
item 4).

## Goal

A browser gets each snapshot change as an SSE event, and can set an override or
force a probe with immediate effect.

## Steps

1. Write the SSE hub in `server/sse.rs`: 1 frame on connect, 1 frame per
   changed snapshot or override, a keepalive each 15 s, at most 16 subscribers,
   `503` above that. A slow or closed client must not block the tick thread,
   and its thread must end.
2. Write `POST /api/quota/override` in `server/writes.rs` with the typed
   validation function of `routing/quota_override.rs` (ticket 04). Do not copy
   the rules.
3. Write `POST /api/refresh`: wake the tick thread through the refresh channel,
   call `tick_with_probe(now, true)`, wait at most 15 s, then answer `200` or
   `202`. It must work with the TUI and with the non-TTY loop.
4. After an override, update the shared snapshot and send 1 SSE frame before
   the response returns.
5. A signal ends all SSE threads, so the collector exits without a delay.

## Done when

- Unit tests with a real listener cover: the first frame, a second frame after
  an override, the subscriber limit, a dropped client, each `400` case of the
  spec, `413`, and a refresh that forces 1 probe with a fake.
- `cargo test --workspace --locked` and
  `cargo clippy --workspace --bins --release --locked -- -D warnings` pass.
