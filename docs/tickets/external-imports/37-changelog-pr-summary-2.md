# 37: Changelog lines and PR summary for the review tool, the broker and the web guides

<!-- horch-ticket: 1 -->
**Persona:** primary `sonnet-feature`, fallback `codex-terra` · **Parallel:** yes
**Kind:** docs
**Review:** none
**Check:** `./scripts/phase-gate.sh`
**Own:** `CHANGELOG.md`, `docs/specs/external-imports.md`, `docs/tickets/external-imports/`

## Goal

`CHANGELOG.md` and the description of PR #467 state all that the run now holds, and the spec and tickets of the run are committed.

## Context

- Ticket 17 wrote the first changelog entries and PR summary. After it, the run added: the command `horch review`, the sandbox broker with `horch ledger commit`, the skill `web-platform-guides` with 211 guides, the alignment of the fleet web skills, and a rebase on main.
- The PR summary of ticket 17 has a list of things that were not included (web guide import, review tool as spec only, broker as design only). That list is now wrong.
- Rules: no source names (no project or company name of an import source) in the changelog. No attribution lines. User-visible entries go under `## Unreleased`; merging publishes a release.
- The orchestrator's copies of the tickets are untracked files in the main checkout: `/Users/matthewscott/repo/v1/multi-herdr/docs/tickets/external-imports/` (files 19 to 38) and use absolute paths.

- An adversarial review of the broker (`/Users/matthewscott/repo/v1/multi-herdr/ai_docs/reports/external-imports/broker-review.md`) found 1 Critical, 3 High and 2 Medium findings. Tickets 50 and 51 fixed some. The section "Adversarial review (2026-11-30)" of `docs/security/sandboxed-pane-horch-access.md` has the status of each. The changelog entry and the PR summary must state what the broker does (git writes of a sandboxed Claude worker go through the parent) and must not call it a security boundary. The PR summary lists the open findings, that agy panes have no broker, and the agy auto-mode risk (R11) as open operator decisions.
- Ticket files 50 and 51 exist too; copy them with the others.

## Steps

1. Read `git log --oneline origin/main..HEAD` and the DONE summaries of the tasks after T-18 (`horch ledger status`, `horch ledger show T-<n>`).
2. Add changelog entries under `## Unreleased` in the style of the file: 1 for `horch review`, 1 for the broker and `horch ledger commit`, 1 for the web platform guides skill and the 4 personas, 1 for the alignment.
3. Copy the ticket files 19 to 38 from `/Users/matthewscott/repo/v1/multi-herdr/docs/tickets/external-imports/` into your worktree. Replace the prefix `/Users/matthewscott/repo/v1/multi-herdr/` with nothing so that paths are repo-relative. Add rows for them to `docs/tickets/external-imports/MAP.md`. Add a section to `docs/specs/external-imports.md` that states the 3 later decisions of the operator (build the review tool, build the broker, import the guides by a 2-stage clean-room).
4. After the task lands, update the PR description with `gh pr edit 467 --body-file <file>`: keep the form of the current description, state what the run holds now, remove the "not included" items that are now built, state the release effect, and list what is still open (take it from the DONE summaries, for example a live check that was not run).
5. Run the Check line before you finish.

## Constraints

- Do not merge the PR.
- Never read, print or use `ANTHROPIC_API_KEY`. No attribution lines in commits.
- Write no code comments (ADR 0004, `scripts/comments/comment_lint.py`).
- If a rebase at the land step has a conflict in an oracle or golden file, take the version of the base, then write the oracles again with `HORCH_BLESS=1` and read the diff.

## Done when

- The Check passes.
- `gh pr view 467 --json body` shows the new description.

## Report

Run `horch ledger finish`, then `horch ledger done`.
