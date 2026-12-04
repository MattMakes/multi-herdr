# 25: Adversarial review of the sandbox broker

<!-- horch-ticket: 1 -->
**Persona:** primary `codex-reviewer`, fallback `architect-reviewer` · **Parallel:** yes
**Kind:** report
**Review:** none
**Check:** none

Design: `docs/security/sandboxed-pane-horch-access.md`, section "Broker design (O1)"

## Goal

Write a review report that states if a steered sandboxed worker can make the broker parent run code outside the sandbox, act for another worker, or move a branch it does not own. The file is `/Users/matthewscott/repo/v1/multi-herdr/ai_docs/reports/external-imports/broker-review.md`.

## Context

- Tickets 21 to 24 of this run built the broker. Find their commits with `git log --oneline origin/main..fleet/external-imports`.
- The threat model table of the design names the attacker and 7 threats.
- `ai_docs/` is gitignored. Write the report at the absolute path above.

## Steps

1. Read the design section and the code of `crates/horch-core/src/messaging/broker.rs`, `crates/horch-core/src/taskledger/git.rs`, `finish/land.rs`, `execution/lifecycle.rs`, `harness/claude.rs`, `harness/antigravity.rs` and the CLI client.
2. For each of the 7 threats, try to break the mitigation by reading the code and by a test in a scratch worktree (`horch ledger worktree scratch`). Check: the report has 1 row for each threat with "holds" or "broken" and the evidence.
3. Test these inputs as a minimum: a symlink path, a path with a newline, a `from` ref that starts with `-`, a commit message with a NUL, a worktree `.git` file that points at another folder, a `.gitattributes` filter in a tracked file, a 16385-byte request, 2 connections at the same time, a request after the task is done.
4. List findings in order of severity: file, line, attack, fix.

## Constraints

- Do not change a file of the repository. The only file you write is the report. Drop the scratch worktree at the end.
- Never read, print or use `ANTHROPIC_API_KEY`.
- Simplified Technical English. Maximum length: 200 lines.

## Done when

The report exists with sections Summary, Threat table, Findings, Tests run.

## Report

Run `horch ledger done`. The summary gives the report path and the count of findings for each severity.
