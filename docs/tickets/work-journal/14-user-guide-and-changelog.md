# 14: Document the work journal in the user guide and the changelog

<!-- horch-ticket: 1 -->
**Persona:** primary `opus`, fallback `backend-developer` · **Parallel:** yes
**Kind:** docs
**Review:** none
**Check:** `cargo test -p horch-core --test all -- architecture_doc:: && python3 scripts/comments/comment_lint.py check`
**Own:** `README.md`, `CHANGELOG.md`

Spec: `docs/specs/work-journal.md` (Solution, Out of Scope).

## Goal

The operator can learn the journal from `README.md`, and the next release notes name it.

## Steps

1. Add a "Work journal" section to `README.md`:
   - `horch journal [--date] [--project] [--json] [--watch]`.
   - The Journal tab of the telemetry page.
   - `horch hooks install`, `remove` and `status`, and the byte-equal round trip.
   - That spawned Claude, Codex and pi workers report hooks with no opt-in.
   - The gaps of Antigravity, OpenCode and Prime.
   - That horch never changes an OTel setting.
   - That the summary call uses the subscription login and removes `ANTHROPIC_API_KEY`.
   - The 400-day retention.
2. Add 1 line under `## Unreleased` in `CHANGELOG.md` for the work journal.

## Done when

The Check passes. Each command in the README section matches `horch --help`.
