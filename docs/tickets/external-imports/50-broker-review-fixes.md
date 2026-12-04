# 50: Broker review fixes: git configuration, time bounds, claim check under the land lock

<!-- horch-ticket: 1 -->
**Persona:** primary `opus-hardening`, fallback `codex-sol` · **Parallel:** yes
**Kind:** bugfix
**Review:** light
**Check:** `./scripts/phase-gate.sh && python3 -I skills/design-system/scripts/test_palette.py`
**Own:** `crates/horch-core/src/taskledger/git.rs`, `crates/horch-core/src/taskledger/finish/land.rs`, `crates/horch-core/src/messaging/broker.rs`, `crates/horch-core/src/messaging/report.rs`

## Goal

Findings F4, F5 and F6 of the adversarial review of the broker are closed, each with a test that fails before the fix.

## Context

- The review report is `/Users/matthewscott/repo/v1/multi-herdr/ai_docs/reports/external-imports/broker-review.md` (gitignored, absolute path). Read all of it. It reviewed `fleet/external-imports` at `1155b4e0`.
- F1 (the pane can write the ledger that the broker trusts) and F2 (no trusted check result) are NOT in this ticket. They need a change of how each worker writes the ledger; the operator decides that. F3 is ticket 51.
- The design is `docs/security/sandboxed-pane-horch-access.md`, sections "Broker design (O1)" and "O1 as built".

## Steps

1. F4, configured git drivers. The hardened runner must not use the git configuration of the user or the system for a command that reads worktree content (add, commit, rebase, diff, status): no global file, no system file, no attributes file outside the repository, and no `filter`, `diff`, `merge` or `textconv` driver that runs a program. The repository configuration stays, because a pane with a broker cannot write it. The push command is the exception: it needs the credential and transport setup of the user; it reads no worktree content. Tests, with a temporary HOME: a global `filter.x.clean` that writes a marker file and a tracked `.gitattributes` that selects it leave no marker after `commit`, `rebase_continue` and the marker check; the same for a `diff` textconv driver and a `merge` driver during a rebase; identity (user.name, user.email) still comes from where the unhardened path gets it, or from the repository, so that a commit does not fail for a missing identity.
2. F4, residual: if the repository configuration itself names a driver, state that in the document as trusted configuration, with the reason.
3. F5, time bounds. Each git child of the broker has a time limit and is stopped (by its PID, and its process group) when the limit ends or the server shuts down. The push does not run while the land lock is held: advance under the lock, release, then push; a second land that waits is not delayed by a slow push. Keep the order of pushes of 1 run branch correct (a later land must not be overwritten by an earlier push: push the current tip, not a remembered commit). Tests with a fake slow git: the request ends with an error inside the limit; the lock is free during a slow push; shutdown returns in a bounded time.
4. F6, revocation. The parent checks the active claim (task still owned by this worker, not done, not cancelled, same attempt) again under the land lock, directly before the ref update. Test: a request waits for the lock, the task is cancelled or given to another worker meanwhile, and the ref does not move.
5. Run the Check line.

## Done when

- The Check passes.
- The DONE summary maps F4, F5 and F6 to test names and states each residual.

## Constraints

- Write each test before the code it tests. State in the DONE summary each test that had no separate red run.
- Do not weaken a refusal that exists. Do not change the wire format except where a step says so.
- Never read, print or use `ANTHROPIC_API_KEY`. No attribution lines in commits. Write no code comments.
- The browser tests of `ui-prop-tester` failed 2 times in this run for reasons outside the change (Chrome start, page list race). Do not change them. If 1 fails in your Check, run finish again and report the count.

## Report

Run `horch ledger finish`, then `horch ledger done`.
