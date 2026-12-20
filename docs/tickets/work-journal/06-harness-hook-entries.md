# 06: Render and edit horch hook entries for each harness

<!-- horch-ticket: 1 -->
**Persona:** primary `opus`, fallback `backend-developer` · **Parallel:** yes
**Kind:** feature
**Review:** full
**Check:** `cargo test -p horch-core --lib -- harness::hooks:: && cargo test -p horch-core --test all -- arch_scan:: && python3 scripts/comments/comment_lint.py check`
**Skills:** `tdd`, `codebase-design`
**Own:** `crates/horch-core/src/harness/hooks.rs`, `crates/horch-core/src/harness/mod.rs`, `crates/horch-core/src/harness/AGENTS.md`, `crates/horch-core/assets/pi/horch-journal.ts`

Spec: `docs/specs/work-journal.md` (Implementation Decisions 1 and 4).

## Goal

1 module in `harness/` knows the hook shape of each harness. It renders the horch hook
entries, merges them into a harness JSON document, finds them by the horch signature, and
removes only them. It installs and removes operator opt-in hooks with a byte-equal round trip.
Ticket 07 calls it from `horch hooks`. Ticket 08 calls it at launch.

## Steps

1. Write the tests first, in the `#[cfg(test)]` module of `hooks.rs`.
2. Render the event map of Decision 1 for Claude (`--settings` and `settings.json` shape, async
   except `SessionEnd` with `timeout: 2`), Codex (`hooks.json`, `SessionEnd` with
   `"async": false` and `timeout: 2`) and Antigravity (`~/.gemini/config/hooks.json`, group
   `horch-journal`). Each command is `<resolved horch> hook --harness <h> ...`, which is the
   horch signature.
3. Write `crates/horch-core/assets/pi/horch-journal.ts`: the pi extension of Decision 1. It
   starts `horch hook --harness pi` detached for mid-session events, caps `session_shutdown`
   at 500 ms, skips `reason === "reload"` and `source === "extension"`, and catches every
   error. It holds no comment. Embed it with `include_str!`.
4. Opt-in install for 1 harness:
   - Config paths: `$CLAUDE_CONFIG_DIR` or `~/.claude/settings.json`; `$CODEX_HOME` or
     `~/.codex/hooks.json`; `~/.gemini/config/hooks.json`; `$PI_CODING_AGENT_DIR` or
     `~/.pi/agent/extensions/horch-journal.ts`.
   - On the first install, record `{ existed_before, pre_sha256, post_sha256, backup_path }` in
     `<state root>/hooks-install-state.json` and the old bytes in
     `<state root>/hooks-backups/<harness>-<hash>`, both `0600`.
   - A second install changes nothing and keeps the first backup.
5. Remove for 1 harness: when the file SHA-256 equals `post_sha256`, restore the backup bytes
   atomically (or delete the file when it did not exist). Else remove only horch entries and
   keep every other key. pi: delete the extension file, and the `extensions/` folder only when
   horch made it and it is empty. Remove when not installed is a no-op.
6. Status for 1 harness: installed or not installed.
7. Never read or write an OTel key. Never touch `~/.pi/agent/settings.json` or Codex `config.toml`.
8. Tests: for each of the 4 harnesses, a fixture with odd key order, odd indentation, an
   operator hook and OTel keys (`OTEL_EXPORTER_OTLP_ENDPOINT`, `CLAUDE_CODE_ENABLE_TELEMETRY`)
   comes back byte-equal after install then remove; an operator edit between install and remove
   survives; a double install has no duplicate entry.
9. Add `hooks.rs` to `crates/horch-core/src/harness/AGENTS.md`.

## Done when

The Check passes. Every `HarnessKind` match for hooks is inside `harness/`.
