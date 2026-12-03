# 21: Broker core: hardened git runner and pure request handler

<!-- horch-ticket: 1 -->
**Persona:** primary `opus-hardening`, fallback `codex-sol` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `./scripts/phase-gate.sh && python3 -I skills/design-system/scripts/test_palette.py`
**Own:** `crates/horch-core/src/messaging/broker.rs`, `crates/horch-core/src/taskledger/git.rs`, `crates/horch-core/src/taskledger/finish/land.rs`

Design: `docs/security/sandboxed-pane-horch-access.md`, section "Broker design (O1)"

## Goal

The hardened git runner and the pure function `broker::handle` exist with their tests. No socket and no CLI change yet.

## Context

- The operator approved the build of the O1 broker on 2026-11-30 and ordered the full implementation.
- The design section is the contract: socket contract, requests, validation, git execution rules, threat model, files that change, test seams. Read all of it before you write code. Where this ticket and the design differ, the design wins; report the difference in the DONE summary.
- The broker is built in 4 tickets in sequence: 21 (hardened git runner and pure request handler), 22 (socket server, pane lifecycle, launch settings), 23 (CLI client mode, `horch ledger commit`, worker prompt), 24 (agy, spooled messages, live check, document). This is ticket 21, the first.
- `worktree_ops.rs` and `finish/mod.rs` were changed by this run (T-9: a failed `git worktree add` removes the new branch). Keep that behaviour.

## Steps

1. Hardened runner in `taskledger/git.rs`: explicit `--git-dir` and `--work-tree` from ledger rows, the back-pointer check of `gitdir`, `-c core.hooksPath=<empty folder>`, `-c core.fsmonitor=false`, `-c protocol.allow=never`, every `GIT_*` variable removed, no agent environment. Tests: the 3 hardened-runner cases of the design (hook marker, forged `.git` file, `GIT_DIR` ignored).
2. Request and reply types with `deny_unknown_fields`, and `handle(line, &Identity, &Executor) -> Reply` with a fake executor in tests: size limit 16384 bytes, shape, unknown verb, unknown field, each field rule, ownership check, and "a refused request runs nothing".
3. Path validation with its tests: `..`, absolute path, leading `-`, `.git`, `.git/`, a symlink that leaves the worktree.
4. Split land into rebase, check and advance in `finish/land.rs`, on the hardened runner. `land_advance` refuses a non-fast-forward, a commit that is not the branch head, and a branch that is not the recorded branch. The unsandboxed path of `horch ledger finish` keeps its behaviour: the existing tests stay green without edits to their assertions.
5. A real executor that calls the ledger functions in process for the 6 verbs (`worktree_new`, `worktree_drop`, `commit`, `land_rebase`, `land_advance`, `worktree_remove`).
6. Run the Check line.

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
- `broker::handle` and the real executor are public in `horch-core` and have no caller outside tests yet.
- The DONE summary lists each test seam of the design that this ticket covers, with test names, and each gotcha for the next broker ticket.

## Report

Run `horch ledger finish`, then `horch ledger done`.
