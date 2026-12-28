# The end of a Claude turn counts as idle for a compaction

The compaction job types `/compact` only into a pane that is idle. Claude Code
reports `working` with the message `1 shell still running` after its turn ends,
as long as a background command of the session runs, and `hc` passes that
status on. A worker that said `COMPACT-READY` and ended its turn then waited
1800 s for an idle status that did not come.

So a Claude pane with the status `working` also counts as idle when its
transcript proves that the turn is over: the newest record of the conversation
is `turn_duration`, or the boundary of a `/compact` that was typed. A message, a
reply, a queued message or a line that horch cannot parse after that record
means that a turn runs. The proof must hold on 2 polls in a row, like the idle
status. The screen is not a proof, because a pane shows an empty input line in
the middle of a turn too. A pane with the status `blocked` never counts as idle.

The job does not stop the background command. The command belongs to the Claude
process, and `/compact` does not end that process. Claude queues a notification
of the command that arrives during the compaction, and starts a turn with it
after the compaction.

When a job fails, the worker gets 1 message as mail, in addition to the
`BLOCKED:` line to the orchestrator. Before the compaction the message says to go
on with the task. After it, the message names the handoff file. It goes
the way of each line of horch to a worker: the pane host types nothing into a
pane that shows a question, because the text would answer it, and the mail stays
until the worker reads it.

## Consequences

- The same rule finds the stop after the compaction, so the worker also gets its
  resume line while the background command runs.
- A notification that arrives before the job types `/compact` starts a turn. The
  job waits for the end of that turn.
- A worker that gets new work after `COMPACT-READY` and does not stop for 1800 s
  still fails the job. The job never compacts in the middle of a turn.
- Only Claude has this rule. The other harnesses keep the idle status alone.
- When Claude Code stops writing `turn_duration`, the job falls back to the idle
  status.
- A worker whose pane is closed gets no message.
