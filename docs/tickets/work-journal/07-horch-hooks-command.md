# 07: Add `horch hooks install`, `remove` and `status`

<!-- horch-ticket: 1 -->
**Persona:** primary `backend-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `cargo test -p horch --test all -- hooks_cli:: && cargo test -p horch-core --test all -- architecture_doc::`
**Skills:** `tdd`
**Own:** `crates/horch/src/cmd/hooks.rs`, `crates/horch/src/cmd/mod.rs`, `crates/horch/src/main.rs`, `crates/horch/tests/hooks_cli.rs`, `crates/horch/tests/all.rs`, `docs/architecture.md`, `GLOSSARY.md`

Spec: `docs/specs/work-journal.md` (Implementation Decision 4, Open Question 4, Testing Decisions item 4).

## Goal

The operator opts in and out with 1 command. `horch hooks install` and `horch hooks remove`
call the harness hooks module of ticket 06, and `horch hooks status` reports the state of each
harness.

## Steps

1. Write `crates/horch/tests/hooks_cli.rs` first and register it in `crates/horch/tests/all.rs`.
   Run the real binary with a temp `HOME`, `CLAUDE_CONFIG_DIR`, `CODEX_HOME`,
   `PI_CODING_AGENT_DIR` and `HORCH_STATE_DIR`.
2. Add `crates/horch/src/cmd/hooks.rs` and the subcommands
   `horch hooks install [--harness <claude|codex|antigravity|pi>]`,
   `horch hooks remove [--harness <h>]` and `horch hooks status [--json]` in `main.rs` and
   `cmd/mod.rs`.
3. Without `--harness`, `install` takes each harness whose binary or config folder exists, skips
   the others, and prints 1 line per harness. `--harness <h>` takes only that harness.
4. After a Codex install, print 1 line that tells the operator to approve the hooks in Codex
   `/hooks`. Do not touch `config.toml`.
5. Tests, for each of the 4 harnesses: install then remove leaves each file byte-equal; an edit
   between install and remove survives; 2 installs give 1 set of entries; remove when absent
   exits `0`; `status` and `status --json` report installed and not installed; no OTel key
   changes; an absent harness folder is not created.
6. Add the `hooks.rs` row to the CLI table of `docs/architecture.md`.
7. Add the term **Operator session** to the Telemetry section of `GLOSSARY.md`.

## Done when

The Check passes.
