# Undelivered lines wait as durable mail for a courier

A line horch cannot be sure it delivered is queued as durable mail, and a
courier process (`crates/horch/src/cmd/mail.rs`) redelivers it.
`post::enqueue_durable` (`crates/horch-core/src/messaging/post.rs`) queues the
line, and the courier starts either after the push or at once, depending on the caller. The order of queue,
push and courier start is chosen so that no line is lost and none is
delivered twice (#67, #177).

## Consequences

- For ordinary lines `Outgoing::courier_after` starts the courier only
  after the push, as before #67. An unbounded push can outlast the
  courier's first redelivery and deliver the same line twice.
- Inside a push budget (`horch done`), `post::queue` starts the
  courier before `done` marks the record done, so a process killed after
  that point still leaves the mail with a courier. The courier's first
  redelivery is 30 s after the enqueue, after the push budget ends, so it
  cannot double-deliver.
- Because `horch done` starts the courier before its own push, the
  first-push record can appear after the courier first sees the mail. Such
  mail is `IfUnpushed`: owed while no first push is recorded.
  `OrchestratorPush::push` sends the owed full-text resend only at the first
  redelivery slot (30 s after creation), so a `done` push still running is
  not doubled.
- `post::queue` and `Queued::push` are 2 calls, because `horch done` needs the
  report on disk before it marks the record done
  ([ADR 0043](0043-horch-done-records-the-work-before-it-closes-its-own-pane.md)).
  `Queued::leave_to_courier` is the end for a line that nobody pushes. A line
  whose mail key was already published gives a `Queued` whose `push` returns
  the earlier status and types nothing.
- When the courier cannot start, `post::queue` with `CourierFailure::TakeBack`
  takes the done report back out. `done` then fails with nothing queued, and its
  retry queues the line once. Every other durable line (a wake) stays
  queued: a wake that is neither queued nor pushed is lost (#67).
- `Courier::settle_empty`: with the queue empty, the courier releases its
  lock, looks at the queue once more and takes the lock back if mail is
  pending. A message enqueued while this courier was deciding to exit found
  the lock held, so its own courier exited at once. Without the second look
  that mail would wait for the next courier.
- A courier keeps its lock only while it can reach a pane or the relay. When it
  reaches none, it releases the lock, waits 1 poll and takes the lock again. If
  another courier has the lock then, it ends. So a courier that can never
  deliver (its process has no access to the pane host) does not stop one that
  can, and a courier still outlives an outage of the pane host.
- A new courier tries for 10 s to get the lock, because the holder can be a
  courier that releases it after its round.
- Mail can pass from 1 courier to another during an outage. So a courier that
  redelivered a line leaves a marker in `redelivered/` beside `pending/`
  (`Mail::mark_redelivered`), and the next courier sends only the digest for
  that mail.
- A push that failed leaves a marker in `missed/` beside `pending/`
  (`Mail::mark_missed`). The supervisor of each worker (`mail::watch_missed`,
  started in `PaneWorker::launch`) looks for marked mail every 5 s, and 1 last
  time when its agent has ended. It starts 1 courier for each new marked mail
  when no courier has the lock. At the last look it starts one also when the
  lock is held, because the holder can be a courier that cannot deliver.
  Pending mail with no marker starts nothing: its push can still run, and a
  courier would then deliver the line a second time.
- Each round, before it reads or writes anything, the courier compares the
  lock file it holds with the file at that path (`fsx::FileAtPath`, device and
  inode). When the path is gone or holds another file, its state folder was
  deleted or replaced, and the courier ends with exit 0. An error that is not
  "not found" does not end it. The watchdog does the same with its ledger file.
- `taskledger_watch::pass` shares 1 push budget across every wake of a
  watchdog pass (#67, #177). An orchestrator pane that is not ready cannot
  stall the pass. Undelivered wakes stay queued and the courier delivers
  them.
- `compact::report`, the BLOCKED line of a resumed prompt
  (`launch::start_typed_prompt`) and `PaneWorker::tell_early_exit` send through
  `post::send`, so each line is queued before it is pushed and the
  pushed line carries its mail id. `compact` sends as
  `Sender::Horch`. The other 2 send as `Sender::Role`, so their BLOCKED line
  opens a question of that worker.
- When `post::send` fails, `compact::report` prints the error and still types
  the line into a registered orchestrator pane. The other 2 senders print the
  error.
- `mail::start_courier` gives the courier the ledger override and the binary
  overrides of its context. A worker process gets them from its brief and not
  from its environment, so a courier that only inherits the environment uses
  the default ledger.
- Task-ledger wakes follow the outbox order: write the row, send, mark
  delivered. `taskledger_wake::send_row` keys each wake's mail by the
  outbox row id (`mail::keyed`), so a replay after a crash before
  `mark_delivered` reuses the first mail file and writes no 2nd one.
- `taskledger_wake::reviews_in` (C3): when the last review of a parent is
  in, it writes the keyed `reviews-in` row, tells the author to run finish,
  then marks the row delivered. A crash before the mark sends the row to
  the orchestrator on the next drain. A failed tell to the author sends it
  to the orchestrator at once.
- An flock stays held while any copy of its file descriptor is open. A
  process spawned by another thread around the moment the courier lock is
  dropped holds a copy until it execs, so the release can come
  milliseconds late. Tests of `mail::acquire_lock` poll up to 5 s for the
  lock instead of expecting it at once.
