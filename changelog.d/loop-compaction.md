- A compaction that fails puts a read-only Codex pane back in plan mode. This
  holds for a request that is not typed, a job that does not start, a job that
  fails and a job whose process is lost. When the pane is busy, horch switches
  it at its next stop. When it does not go back, the report names the command.
- horch types the resume line up to 3 times when the backend refuses it. When
  the worker gets no resume line, the report tells the orchestrator to send
  the worker to its handoff file.
- A worker that works after its compaction is a complete compaction, also when
  horch never sees it stop. horch waits at most 30 minutes for a stop and
  reports no failure.
- horch no longer compacts a worker 2 times when the harness compacts it while
  the job waits. A `/compact` that the harness rejects no longer counts as
  done because of an older compaction.
- A handoff file that a worker already used no longer looks new, so a second
  `horch compact` types nothing.
- After 2 compactions in a row with no known token count, a session that is
  still over its threshold goes to the handoff route.
- A compaction job that is lost no longer marks the next session of the same
  role as `compact-lost`. That session gets its context warning again.
