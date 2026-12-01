# 27: Document the web UI, the overrides and the invocation log

<!-- horch-ticket: 1 -->
**Persona:** primary `opus`, fallback `sonnet-feature` · **Parallel:** yes
**Kind:** docs
**Check:** `cargo test --workspace --locked && scripts/check-req-coverage.sh`
**Skills:** `document`
**Own:** `README.md`, `CHANGELOG.md`, `GLOSSARY.md`, `docs/README.md`, `docs/architecture.md`, `docs/command-flow.md`, `docs/specs/telemetry.md`

Spec: `docs/specs/telemetry-ui.md`.

## Goal

A reader of the README can open the UI, set an override and find each new file.

## Steps

1. README: replace the screen text in "The telemetry space and usage limits".
   Add the URL, `telemetry url`, `telemetry open`, `quota set`, `quota clear`,
   the local-only security rules, the files and their 400-day retention.
2. `docs/specs/telemetry.md`: point to `docs/specs/telemetry-ui.md` for the UI,
   the HTTP API and the new files.
3. `docs/architecture.md` and `docs/command-flow.md`: name the server and the
   new modules. The collector path in `command-flow.md` is out of date.
4. `GLOSSARY.md`: invocation, manual override, forced state, quota history.
5. `CHANGELOG.md`: add user-visible lines under `## Unreleased`. Say that the
   terminal screen and `horch telemetry render` are gone.
6. Run each command that you document, on a scratch `HORCH_STATE_DIR` and a
   scratch `HORCH_LEDGER_DB`.

## Done when

The Check passes, and each documented command and flag exists in `--help`.
