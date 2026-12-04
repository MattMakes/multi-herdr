# 23: Broker client mode in the CLI, `horch ledger commit` and the worker prompt

<!-- horch-ticket: 1 -->
**Persona:** primary `rust-developer`, fallback `codex-sol` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `./scripts/phase-gate.sh && python3 -I skills/design-system/scripts/test_palette.py`
**Own:** `crates/horch/src/cmd/taskledger.rs`, `crates/horch/src/cmd/worktree.rs`, `crates/horch/src/cmd/taskledger_finish.rs`, `crates/horch-core/src/prompts.rs`, `crates/horch-core/src/messaging/broker.rs`, `crates/horch-core/src/runtime/process.rs`

Design: `docs/security/sandboxed-pane-horch-access.md`, section "Broker design (O1)"

## Goal

With `HORCH_BROKER_SOCKET` set, `horch ledger worktree new`, `worktree drop`, the new `horch ledger commit -m <message> -- <paths>` and `horch ledger finish` do every `.git` write through the broker, and a sandboxed worker is told to commit with `horch ledger commit`.

## Context

- The operator approved the build of the O1 broker on 2026-11-30 and ordered the full implementation.
- The design section is the contract: socket contract, requests, validation, git execution rules, threat model, files that change, test seams. Read all of it before you write code. Where this ticket and the design differ, the design wins; report the difference in the DONE summary.
- The broker is built in 4 tickets in sequence: 21 (hardened git runner and pure request handler), 22 (socket server, pane lifecycle, launch settings), 23 (CLI client mode, `horch ledger commit`, worker prompt), 24 (agy, spooled messages, live check, document). This is ticket 23; it starts after 20 and 22.
- Tickets 21 and 22 landed the broker. Read their DONE summaries with `horch ledger show`.
- Ticket 20 added the `review` command to `crates/horch/src/main.rs`. Keep it.

## Steps

1. A small client: connect, send 1 JSON line, read 1 reply line, map `ok: false` to an error with the text of the parent.
2. Client mode for `horch ledger worktree new` and `drop`. Test: with `HORCH_BROKER_SOCKET` pointing at a fake server, the command sends 1 request and runs no git.
3. New subcommand `horch ledger commit -m <message> -- <paths>`. With a broker it sends `commit`. Without a broker it runs the same add and commit locally through the hardened runner.
4. `horch ledger finish` with a broker: the steps that run code (check, recheck, the check inside land) run in the sandbox as today; land calls `land_rebase`, then the check, then `land_advance`; cleanup calls `worktree_remove`. The `pr` step does not change.
5. `prompts.rs`: a worker that has a broker is told to commit with `horch ledger commit`; other workers keep their text. Update the golden tests and read the diff.
6. Close the open gap G2 of T-22 (a conflict in `land_rebase`). Decision of the orchestrator, 2026-11-30: add 2 verbs to the broker (`crates/horch-core/src/messaging/broker.rs`, and the executor), with tests first.
   - `land_rebase` on a conflict does not abort. It leaves the rebase stopped, and replies `ok: true`, `conflict: true`, `files: [<paths with conflicts>]`. The worktree files hold the conflict markers, and the agent can edit them because the worktree is writable.
   - `rebase_continue` with `paths` (the same path rules as `commit`): the parent runs `git add -- <paths>`, then the rebase continue with no editor (`GIT_EDITOR=true` set by the parent, `core.editor` forced, hooks off as for each request). The reply is `head`, or `conflict: true` with `files` for the next stopped commit. It is refused when no rebase is in progress, or when a path still holds a conflict marker of git (unmerged entry after the add is not possible; check `git diff --check` for markers and refuse).
   - `rebase_abort`: the parent aborts the rebase and the branch is as before `land_rebase`. `land_advance` and `commit` are refused while a rebase is in progress.
   - `horch ledger finish` in client mode: on `conflict: true` it stops the land step with a message that lists the files and the 2 commands. Add the commands `horch ledger rebase-continue -- <paths>` and `horch ledger rebase-abort` (client mode only; without a broker they print that the worker can use git directly). The worker prompt text of step 5 names them.
   - Tests: a conflict stops and lists the files; continue after a correct edit gives a head that descends from the base; continue with a marker left is refused; abort restores the old tip; a hook marker file does not appear during continue; `commit` is refused during a stopped rebase.
7. Gotchas of T-22 that are yours: G1 (the prompt must say that each git command that writes fails, so use `horch ledger commit`), G3, G4 (`runtime/process.rs` `PANE_IDENTITY_ENV` must remove `HORCH_BROKER_SOCKET` from a child that is not the agent's own horch command; add a test).
8. Run the Check line.

## Constraints

- The parent never runs code from a worktree. The agent never runs code outside its sandbox.
- No agent text becomes a git option. Paths go after `--`.
- Write each test before the code it tests.
- No new crate dependency unless `scripts/check-deps.sh` already allows it.
- Never read, print or use `ANTHROPIC_API_KEY`. No attribution lines in commits.
- Write no code comments (ADR 0004, `scripts/comments/comment_lint.py`).
- If a rebase at the land step has a conflict in an oracle or golden file, take the version of the base, then write the oracles again with `HORCH_BLESS=1` and read the diff.

## Done when

- The Check passes.
- `horch ledger commit --help` prints its usage.
- Without `HORCH_BROKER_SOCKET`, each existing end-to-end test passes with no change to its assertions.
- The DONE summary lists each test seam of the design that this ticket covers, with test names, and each gotcha for the next broker ticket.

## Report

Run `horch ledger finish`, then `horch ledger done`.
