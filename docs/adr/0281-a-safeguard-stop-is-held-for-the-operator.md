# A safeguard stop is held for the operator

A safeguard of the model can stop the answer of a worker. The worker then gets no
turn in which it can report the stop, so a rule in its briefing does not help.
In a live workflow run (2026-12-29) the watchdog saw only a silent worker. It
queued the task again 2 times, the 2nd time for the fallback teammate, and each
new worker was stopped at the same work.

What happens after a safeguard stop is a decision of the operator. So `horch`
holds the task with the reason `safeguard stop: the operator decides` and sends
the orchestrator 1 question. It starts no 2nd attempt, no fallback teammate and
no other model.

`tasks::requeue` looks for the stop, because each path to a new attempt goes
through it: a reap by the watchdog, an agent that exits, `horch ledger reap`
and `horch ledger stop`. `horch` reads the last 1 MiB of the transcript and
takes the last turn of the main agent. In a Claude transcript:

- An `assistant` entry with the `stop_reason` `refusal` is a stop.
- A `user` entry with `refusalRetry: true` is the notice of Claude Code after a
  stop. Its text is not compared.
- Another `assistant` entry after them is a normal turn, so there is no stop.

In a Codex transcript, a `task_complete` event with the error `cyber_policy` is
a stop, and the next `task_started` event ends it. 3 kept transcripts show it.

Claude Code tries 1 time to go on after the notice. In 7 kept transcripts where
it did, the next turn came after 2 to 55 s. So the watchdog ends a worker only
when its transcript is unchanged for 120 s and Herdr does not show `working`.
It does not wait for the 3 checks of a stalled worker.

## Consequences

- The hold is an operator hold. `horch ledger requeue T-<n> "<reason>"`
  releases it without a change to the ticket, and the stopped attempt does not
  count against the attempt limit.
- The pane of the stopped worker closes. The transcript and the worktree stay.
- A transcript that `horch` cannot read, or a stop more than 1 MiB before its
  end, counts as no stop. The rules for a stalled worker then apply.
- The other harnesses: not known. No transcript of them was examined, so `horch`
  finds a stop only in a Claude or a Codex transcript.
- `horch ledger stop` names a task as queued again only when it is. It does not
  send the question, because the orchestrator runs it. `horch ledger status`
  shows the hold.
