# 51: A pane with a broker writes only its own worktree root; review results in the document

<!-- horch-ticket: 1 -->
**Persona:** primary `opus-hardening`, fallback `codex-sol` · **Parallel:** yes
**Kind:** bugfix
**Review:** light
**Check:** `./scripts/phase-gate.sh && python3 -I skills/design-system/scripts/test_palette.py`
**Own:** `crates/horch-core/src/harness/claude.rs`, `crates/horch-core/src/taskledger/worktree_ops.rs`, `docs/security/sandboxed-pane-horch-access.md`, `docs/live-checks/sandbox-broker.md`, `scripts/live/sandbox-broker.sh`

## Goal

Finding F3 of the adversarial review is closed or proved not closable in the harness: a Claude pane with a broker can write the files of its own task worktree and of no other worker's worktree. The security document states the result of the review for each finding.

## Context

- The review report is `/Users/matthewscott/repo/v1/multi-herdr/ai_docs/reports/external-imports/broker-review.md` (gitignored, absolute path). Ticket 50 fixed F4, F5 and F6; read its DONE summary with `horch ledger show`.
- Today the launch grants writes to the shared `.worktrees` folder (`harness/claude.rs`), and Claude Code lets a pane write its working directory, which is the project.
- The record id of the pane is known at launch. The task and the worktree name are not: the worker claims a task later and asks `worktree_new`.

## Steps

1. Probe first, with real `claude -p` runs in the form of `scripts/live/sandbox-broker.sh` (isolated state root, worktree binary, never the installed horch): find a settings form in which a pane can write `<project>/.worktrees/<record id>/` and cannot write `<project>/.worktrees/<other>/` or the files of the main checkout. Test deny-then-allow precedence, a working directory other than the project, and `additionalDirectories`. Record each form and result.
2. If a form works: with a broker, `worktree_new` creates the worktree under the root of the record (`.worktrees/<record id>/<name>`, or the form the probe found), and the launch grants writes only to that root. Workers without a broker keep the paths of today. Keep `horch worktree list`, triage, cleanup and the steward working with the new path: find each place that assumes `.worktrees/<name>` with a search, and add tests. Add the 2 cases to the live check script: own root write passes, other root write fails.
3. If no form works: change no path. Send `horch tell orchestrator "QUESTION: ..."` with the evidence and the options, and end your turn.
4. Document, section "Adversarial review (2026-11-30)": 1 row for each finding F1 to F6 with severity, status (fixed in which commit, or open) and the residual. For F1 and F2 state plainly: the broker moves git writes to the parent, but it is not a security boundary against a steered pane with `horch_access: full`, because that pane writes the ledger and the check evidence; closing it needs ledger writes through the parent and a check result that the parent can trust. Update "O1 as built", the threat table verdicts and the "Ranked list" to agree.
5. Run the live check script again on the final commit and update `docs/live-checks/sandbox-broker.md` with the dated result.
6. Run the Check line.

## Done when

- The Check passes.
- The live check file has a result for the final commit, with the 2 new cases or the reason they do not exist.
- The document has the review section and no sentence that contradicts it.

## Constraints

- Write each test before the code it tests. State in the DONE summary each test that had no separate red run.
- Do not weaken a refusal that exists. Do not change the wire format except where a step says so.
- Never read, print or use `ANTHROPIC_API_KEY`. No attribution lines in commits. Write no code comments.
- The browser tests of `ui-prop-tester` failed 2 times in this run for reasons outside the change (Chrome start, page list race). Do not change them. If 1 fails in your Check, run finish again and report the count.

## Report

Run `horch ledger finish`, then `horch ledger done`.
