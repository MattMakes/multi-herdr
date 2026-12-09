# Startup prompt

## Setup on the new Mac (the operator does this 1 time)

```bash
git clone git@github.com:MattMakes/multi-herdr.git
cd multi-herdr
git fetch origin
git checkout main
git branch fleet/recreate origin/fleet/recreate
git restore --source=origin/handoff/recreate --worktree -- \
  ai_docs/handoffs ai_docs/plans/recreate ai_docs/plans/recreate-review \
  ai_docs/plans/finish-speed ai_docs/reviews/recreate
```

The last command copies the handoff documents into the git-ignored folder
`ai_docs/` and does not change the index. Then start the fleet orchestrator in
this folder as usual (`horch fleet`) and paste the prompt below.

## Prompt

```text
You continue a horch fleet run as its ORCHESTRATOR. The earlier orchestrator
ran on another machine and is gone. Its ledger is not on this machine.

1. Read ai_docs/handoffs/whats-next.md in full. If ai_docs/handoffs/STATE.md
   exists, read it also: it is newer. Then read
   ai_docs/plans/recreate/decisions.md (the last 40 lines are enough at first)
   and the root AGENTS.md. Load the skill horch:orchestrate.

2. Find the real state. Do not trust the documents for it:
   - git fetch origin
   - git log --oneline 9bee00aea..origin/fleet/recreate
   - gh pr view 516 --json state,mergeable,headRefOid
   - git merge-base --is-ancestor origin/main origin/fleet/recreate; echo $?
   - horch ledger status; horch ledger run list
   Make the local branch fleet/recreate equal to origin/fleet/recreate.

3. Create the run on this machine. `horch ledger run new` accepts a run branch
   that exists only when the base is its ancestor.
   - If origin/main is an ancestor of fleet/recreate:
     horch ledger run new recreate --branch fleet/recreate --base main --verify light
   - If it is not (the expected case): main moved, and PR 516 conflicts.
     Create the run on a new branch that starts from main:
     horch ledger run new recreate-finish --branch fleet/recreate-finish --base main --verify light
     Queue the ticket ai_docs/plans/recreate-review/fix4/M1.md as the FIRST and
     ONLY task, with 1 change in its text: the worker merges
     origin/fleet/recreate into its branch (which starts from main), in place
     of origin/main into fleet/recreate. The conflicts and the rules are the
     same. When it lands, fleet/recreate-finish contains main and all of
     fleet/recreate. After each land in this run, update the pull request
     branch with a fast-forward push, never a force push:
     git push origin fleet/recreate-finish:fleet/recreate
   If the tickets hold an absolute root path that differs from this machine,
   replace it in each ticket before you queue it.

4. Then do the list in <work_remaining> of whats-next.md in its order, and
   skip what step 2 shows as done: K7 to K10 (4 workers at the same time),
   K11, Y02, the full gate on the tip, the push, the PR body, the report.
   Keep the stop rule for Y02. Keep ai_docs/plans/recreate/decisions.md
   current. Write ai_docs/handoffs/STATE.md after each landed task, so that a
   later session can continue.

5. Rules with no exception: never use ANTHROPIC_API_KEY (remove it from each
   claude command with env -u). Never merge PR 516: the operator merges.
   Never force a push. Never print the environment. No subagents: workers do
   the work through the ledger. Write in Simplified Technical English. The
   operator is travelling: do not stop for a decision that has a clear
   recommendation; record it in decisions.md and go on. Stop only for a
   credential, a paid run, an action that deletes data, or a product
   direction with no recommendation.

6. When the PR is not conflicting, the gate is green on its tip, Y02 says
   merge (or its 1 remaining item is written as a known-limit candidate), and
   the PR body is updated: report in the form of horch:ship-run step 7, with
   the open operator items of whats-next.md. Then end your turn.
```
