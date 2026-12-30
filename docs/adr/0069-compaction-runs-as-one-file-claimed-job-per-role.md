# Compaction runs as 1 file-claimed job per role

A compaction job for a role is claimed by files under
`<state_root>/compact/` (`crates/horch-core/src/compaction/jobfile.rs`).
The job file is created with `create_new`, so 2 jobs for 1 role cannot both
run: the second gets `AlreadyExists`. The job types 1 line into the harness
pane, and `compaction::job` judges the outcome from what the pane shows.

The job types only into a pane that is idle. Claude Code reports `working`
after its turn ended, as long as a background command of the session runs, and
a worker then waited 1800 s for an idle status that did not come. So a Claude
pane also counts as idle when its transcript proves on 2 polls in a row that
the turn is over. The screen is no proof: a pane shows an empty input line in
the middle of a turn too.

## Consequences

- The job never compacts in the middle of a turn, and it does not stop the
  background command, which outlives `/compact`. A worker that gets new work
  after `COMPACT-READY` and does not stop fails the job.
- When Claude Code stops writing the end of a turn to its transcript, the job
  falls back to the idle status. The other harnesses have only that status.
- When a job fails, the worker gets 1 message as mail, so that it goes on with
  its task or its handoff file. It is not typed into a pane that shows a
  question, because the text would answer it.
- A start works under a directory lock and checks liveness again before it
  removes the files of a lost job, so 2 callers cannot remove each other's
  new job. The job log stays.
- A lost job is claimed with a second `create_new` file. Only the 1 caller
  that created it records the `compact-failed` event, so the event is
  recorded once.
- Compaction instructions with a line break are refused, because the second
  line would be typed as a separate prompt.
- A failure is the first harness failure line that the pane shows more often
  after the send than before. The check counts occurrences and does not
  compare positions: a TUI redraws its screen and old lines leave the
  scrollback, so neither position nor presence tells an old line from a new
  one.
- Each state of a compaction row has a briefing instruction id that never
  changes once published, because the briefing files key their instruction
  by it.
