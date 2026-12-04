# 10: Serve the page, the assets and the snapshot from the collector

<!-- horch-ticket: 1 -->
**Persona:** primary `rust-developer`, fallback `opus` · **Parallel:** yes
**Kind:** security
**Review:** full
**Skills:** `tdd`, `api-contracts`
**Own:** `Cargo.lock`, `crates/horch/Cargo.toml`, `crates/horch-core/tests/nfr.rs`, `scripts/check-deps.sh`, `crates/horch/src/cmd/telemetry/mod.rs`, `crates/horch/src/cmd/telemetry/screen.rs`, `crates/horch/src/cmd/telemetry/collector.rs`, `crates/horch/src/cmd/telemetry/server.rs`, `crates/horch/src/cmd/telemetry/server/`, `crates/horch/ui/`, `crates/horch-e2e/tests/telemetry_server_smoke.rs`
**Do not touch:** `crates/horch/ui/charts.js`, `crates/horch/ui/tables.js`, `crates/horch/ui/format.js`, `crates/horch/src/main.rs`

Reference: `ai_docs/designs/telemetry-ui/mock-d.html` (page frame only).
Spec: `docs/specs/telemetry-ui.md` (sections 3.4, 4.1, 6.1, 6.2, 6.3 `GET /`,
`GET /assets/*` and `GET /api/snapshot`, 9.2 item 4).

## Goal

A live collector, with or without the TUI, answers `GET /`, `GET /assets/*` and
`GET /api/snapshot` on `127.0.0.1`, and rejects each request that breaks
section 6.2.

## Steps

1. Add `tiny_http` 0.12 to `crates/horch/Cargo.toml` with no TLS, and to the
   allowlists in `nfr.rs` and `scripts/check-deps.sh`.
2. Move the collector tick to `collector.rs`: 1 function that ticks, updates
   `SharedState` and wakes the subscribers. Both the TUI path (`LiveFeed` in
   `screen.rs`) and the non-TTY loop call it. The process keeps the collector
   lock for its whole life (ADR 0160). Ticket 26 deletes `screen.rs`, so keep
   nothing that the server needs there.
3. Write `server.rs`: port choice, `server.json` (mode `0600`, removed on a
   clean exit), the acceptor, 4 workers, the bounded queue, shutdown. A bind
   failure warns and the ticks continue. Take the port from
   `ctx.settings.telemetry_port`.
4. Write `server/security.rs`: `Host`, `Origin`, the constant-time token check,
   the body limit and the response headers. Every POST passes through it, also
   an unknown route.
5. Write `server/assets.rs`: the `include_bytes!` table. Create a minimal
   `index.html` and an empty stub module for each file that tickets 14 to 20
   own: `styles.css`, `app.js`, `api.js`, `state.js`, `dialogs.js`, `live.js`,
   `views/{overview,pools,teammates,sessions,explore,system}.js` and
   `drawers/{session,teammate}.js`. Each stub default-exports an empty object.
   Those tickets then never edit `assets.rs`.
6. Create `server/sse.rs`, `server/writes.rs` and `server/api.rs` with the
   handler signatures that the router calls. Each answers `404` JSON. Tickets
   11 and 12 fill them and do not edit `server.rs`.
7. Write `GET /api/snapshot` in full, with `server`, `files`, `data_coverage`
   and `filter_options`. Send no prompt text, email or account id (TEL-11).
8. Add the unit test `ui_assets_serve_every_file`: each file under
   `crates/horch/ui/` is in the table with the right content type. Every UI
   ticket runs it by the name filter `ui_assets`.
9. Build on Windows too: CI runs `cargo build --workspace --locked` there.

## Done when

- The smoke test starts a collector with `HORCH_TELEMETRY_PORT=0`, reads the 3
  routes, gets `403` for a wrong `Host`, gets `404` for `/assets/../x`, and
  sees the port fallback when a test listener holds the port.
- `GET /` carries the token meta tag and a CSP with no `'unsafe-inline'`.
- `server.json` is gone after SIGTERM.
- `cargo test --workspace --locked`, `scripts/check-deps.sh` and
  `cargo clippy --workspace --bins --release --locked -- -D warnings` pass.
