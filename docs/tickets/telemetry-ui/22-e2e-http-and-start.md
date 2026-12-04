# 22: Test the HTTP API, SSE, security and start wiring end to end

<!-- horch-ticket: 1 -->
**Persona:** primary `qa-engineer`, fallback `opus` · **Parallel:** yes
**Kind:** quality
**Review:** light
**Check:** `cargo build --workspace --bins --locked && cargo test -p horch-e2e --locked --test telemetry_ui_api --test telemetry_ui_security --test telemetry_ui_start`
**Skills:** `tdd`, `api-contracts`
**Own:** `crates/horch-e2e/tests/telemetry_ui_api.rs`, `crates/horch-e2e/tests/telemetry_ui_security.rs`, `crates/horch-e2e/tests/telemetry_ui_start.rs`

Spec: `docs/specs/telemetry-ui.md` (section 6, section 9.2 items 2, 4 and 5).

## Goal

Hermetic tests with the real binary prove every route, every security rule and
the start wiring.

## Steps

1. Use the e2e `Harness` and `HORCH_TELEMETRY_PORT=0`. Do not edit the harness.
   Read the port from `server.json`.
2. API: each `/api/*` route against fixture transcripts and ledgers; a `400`
   and a `404` case for each; the totals of `/api/breakdown` equal those of
   `horch usage --json` for the same window.
3. SSE: the first frame, a second frame after an override, a clean end on
   SIGTERM.
4. Security: each case of section 9.2 item 4, on both POST routes. Also: an
   oversize body, a `..` asset path, no `Access-Control-Allow-Origin` header on
   any response, mode `0600` on `server.json`, and a listener on loopback only.
5. Port: the fallback when a test listener holds the recorded port.
6. Start: the fleet line, `telemetry url`, `telemetry open` with a fake
   `HORCH_BROWSER_BIN`, and a second collector that does not start a second
   server.
7. Scan each response and the state directory for the TEL-11 sentinels
   (`SENTINEL-CONTENT`, the fixture emails, `acct_`): 0 hits.
8. Never accept a flaky test. Wait on a condition, not on a time. End each
   process by its pid. A test that fails because of a defect stays red: send
   QUESTION: with the evidence.

## Done when

The Check passes 3 times in a row.
