# 24: Broker for agy panes, spooled message access, live check and document

<!-- horch-ticket: 1 -->
**Persona:** primary `opus-hardening`, fallback `codex-sol` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `./scripts/phase-gate.sh && python3 -I skills/design-system/scripts/test_palette.py`
**Own:** `crates/horch-core/src/harness/antigravity.rs`, `docs/security/sandboxed-pane-horch-access.md`, `docs/live-checks/sandbox-broker.md`, `crates/horch-core/src/messaging/report.rs`, `crates/horch-core/src/messaging/broker.rs`

Design: `docs/security/sandboxed-pane-horch-access.md`, section "Broker design (O1)"

## Goal

A sandboxed agy pane uses the broker, a `report` pane can read its spooled messages, a live check proves the full path for a Claude pane and an agy pane, and the security document states the broker as built.

## Context

- The operator approved the build of the O1 broker on 2026-11-30 and ordered the full implementation.
- The design section is the contract: socket contract, requests, validation, git execution rules, threat model, files that change, test seams. Read all of it before you write code. Where this ticket and the design differ, the design wins; report the difference in the DONE summary.
- The broker is built in 4 tickets in sequence: 21 (hardened git runner and pure request handler), 22 (socket server, pane lifecycle, launch settings), 23 (CLI client mode, `horch ledger commit`, worker prompt), 24 (agy, spooled messages, live check, document). This is ticket 24, the last; it starts after 23.
- Tickets 21 to 23 landed the broker and the CLI client mode. Read their DONE summaries with `horch ledger show`.
- The installed `horch` on this machine does not have the broker. For the live check, build the binary of your worktree and run the check with that binary in an isolated state root. Do not run `just install` and do not replace `~/.local/bin/horch`.
- 2 open questions of the design are yours to answer by test: can an agy `--sandbox` command connect to a Unix socket and with which setting, and can it read `<state root>/messages`.

## Steps

1. Answer the 2 open questions with a real agy pane or `agy --sandbox` command. Write the evidence into the document.
2. `harness/antigravity.rs`: pass `HORCH_BROKER_SOCKET` and open the socket for the sandbox if agy needs a setting. If agy cannot connect to a Unix socket, send `horch tell orchestrator "QUESTION: ..."` with the evidence and 2 options, then end your turn.
3. Spooled messages (design section "Related: spooled messages"): add a `message` verb to the report socket that returns the text of 1 spooled message addressed to the role of the pane, with tests that a pane cannot read a message of another role and cannot give a path.
4. Live check `docs/live-checks/sandbox-broker.md`, in the form of the other files in that folder: a sandboxed Claude pane and a sandboxed agy pane each run `horch ledger worktree new`, `horch ledger commit` and `horch ledger finish` with no orchestrator help. Run it and record the output. If a harness is not installed, record that as "not run" with the reason; do not record a pass.
5. Update the document: change "Not built" to the built state, add a section "O1 as built" (commits, files, tests, residual risks), and update the "Ranked list".
6. Gotchas of T-22 that are yours (read its DONE summary, G5 to G11):
   - G5: a socket path longer than the OS limit (103 bytes on macOS) stops the worker launch. Make the launch fail with a clear message that names the path and the limit, or use a short path form; add a test.
   - G8: the live check must show 4 things: Claude connects to its exact socket path; a pane cannot connect to the broker of another pane; agy connects; and state "Linux: not run" if you have no Linux host.
   - G9: state in the document that the agy file tools can write outside the OS sandbox and what that means for the hooks folder.
   - G11: `Server::drop` waits without end when its socket file was deleted. Fix it with a test (the drop returns in a bounded time), for the report server and the broker server.
   - The live check also covers a land with a conflict: `horch ledger rebase-continue` and `rebase-abort` of ticket 23.
7. Run the Check line.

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
- The live check file exists and states pass, fail or not run for each harness, with output.
- The document has no sentence that says the broker is not built.
- The DONE summary lists each test seam of the design that this ticket covers, with test names, and each gotcha for the next broker ticket.

## Report

Run `horch ledger finish`, then `horch ledger done`.

## Addendum (orchestrator, 2026-11-30, after T-23)

Read the DONE summary of T-23 (`horch ledger show T-23`), section "GOTCHAS FOR T-24". These decisions are part of this ticket. Write each test first.

A1. Push after a land (gotcha 1). The sandbox cannot update `refs/remotes`. Decision: the parent pushes. After `land_advance` moves the base, the parent pushes the base branch to the remote that the run row records, with the hardened runner. The remote name and the branch come from the ledger, never from the request. Allow the transport only for this 1 command. The reply gains `pushed: true|false` and, on a failure, the git text; a failed push does not undo the land, and `horch ledger finish` reports it as the unsandboxed path does. `worktree_remove` must not need a fetch by the agent: the parent has the refs. Tests: with a local bare remote, a broker land moves the remote branch; a push failure gives `pushed: false` and the land stays.
A2. Sweep workers (gotcha 2). First find out if a comment-sweep or code-sweep worker can get a sandbox and a broker (read the teammate files and "Who gets a broker"). If it can: the `commit` verb of such a worker acts on the worktree of the task that its sweep task names in the ledger, and on no other worktree; the request still names no task and no path outside that worktree. Add tests for the allowed case and for a sweep worker that tries another worktree. If it cannot (no sandbox block today): state that in the document as a limit, with the rule that a sandboxed sweep persona needs this work, and build nothing.
A3. Marker check (gotcha 3). `rebase_continue` must not refuse a resolved file because of 1 line of 7 `=`. Refuse only when git reports the path as unmerged after the add, or when the file holds a start marker line and an end marker line of a conflict. State the `.gitattributes` limit in the document.
A4. Gotchas 4 to 7: state 4, 5 and 6 in the document under residual behaviour. Gotcha 7 is your live check.
A5. The test `ui-prop-tester` `test_external_with_create_target_opens_and_closes_its_own_page` failed 1 time in T-23 and passed 3 of 3 reruns. Do not change it. If it fails in your Check, run finish again and report the count.
