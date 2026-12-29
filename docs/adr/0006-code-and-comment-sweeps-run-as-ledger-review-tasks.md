# Code and comment sweeps run as ledger review tasks

Work that a skill would hand to subagents runs as ledger review tasks that
fleet workers claim, because a fleet pane never starts a subagent. The
code-sweep and comment-sweep finish steps of a task
(`crates/horch-core/src/taskledger/finish/`) both work this way: horch
queues review tasks, a fleet worker claims each one, and the author waits
for them before it lands.

## Consequences

- The code-sweep step runs the review of the `code-sweep` skill through
  the ledger. Each reviewer becomes a review task, with its prompt and the
  diff in its ticket file, and horch merges the findings with the verdict
  rules of the skill. Only the orchestrator waives a finding that blocks
  (`horch ledger waive`).
- The state of a sweep belongs to the task, not to the worker, so a
  replacement worker with the same tree reuses it. A new code-sweep round
  cancels the open reviews of the old one as superseded.
- The code-sweep loop is bounded by the `Review` mode of the task. A later
  round reviews only the change since the last reviewed tree, and a
  finding keeps its id across rounds, so answers and waivers carry. After
  the last round, a blocking finding without an answer or a waiver becomes
  a QUESTION to the orchestrator and not another round.
- A report that horch cannot read fails the step. A guess at its format could
  lose a finding.
- A reviewer delivers with the permissions of its teammate file, and no
  permission is loosened for a sweep. A reviewer that can write files writes its
  findings file. One that cannot gives the findings to `horch ledger done` on
  stdin with their counts, because a cut report can still have the right form.
- An open Critical finding stays open until a reviewer writes that it is fixed
  or the orchestrator waives it: a later round reviews only the change, so its
  silence does not prove a fix. An Important finding that no reviewer writes
  again counts as fixed.
- A new wording does not settle an answer that a reviewer rejected, until the
  reviewers of a next round rule on it. In the last round it does, because the
  orchestrator has the QUESTION by then.
- The comment-sweep step removes the comments that a task added. Unlike a
  code-sweep reviewer, its worker edits: it deletes the comments in the
  author's work folder and commits there. The commit moves the tree, so
  `check` runs again before the land.
- The number of comment sweeps in a task is limited, and a sweep that the
  orchestrator cancels passes the step: the cancel is its ruling.
