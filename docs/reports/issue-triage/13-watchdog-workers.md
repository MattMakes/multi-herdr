# Issue triage 13: watchdog and workers

## #395 INVALID

Evidence: The direct path and the reconcile pass already write the same outbox
key, so they cannot write 2 rows. The direct path is `taskledger_wake::reviews_in`
(`crates/horch/src/cmd/taskledger_wake.rs:219`). The reconcile pass is
`try_reconcile_lost` (`crates/horch/src/cmd/taskledger_wake.rs:345`). Both build
the wake with `reviews_in_wake` (`OutboxEvent::ReviewsIn`, key = the parent task),
and `outbox::write_now` returns `Written::Exists` for the second write
(`crates/horch-core/src/taskledger/outbox.rs:74`). The test
`trf_51_a_lost_reviews_in_wake_is_written_once`
(`crates/horch/src/cmd/taskledger_watch.rs:1052`) proves 1 row after both paths
write. The proposed fix of the issue is therefore already the code.

`REVIEWS_IN_AFTER_S` (`crates/horch-core/src/taskledger/watchdog.rs:888`) does
not prevent a duplicate. It gives the direct path the first write, because only
the writer of a new row tells the author in its pane
(`taskledger_wake.rs:224-244`). When the reconcile pass writes first, the direct
path gets `Written::Exists` and only drains the row to the orchestrator
(`taskledger_wake.rs:226`). A slow direct path loses only the direct tell, and
the orchestrator still gets the wake. Removing the 60 s window removes the
direct tell for most rounds. That costs more than it gives.

Change: none.

## #396 INVALID

Evidence: `checks` has 1 writer, `watchdog.rs:459`. Every note that starts with
`HERDR_ONLY` (`watchdog.rs:72`) is built in `herdr_fallback` from that same
constant (`watchdog.rs:120`, `:130`, `:137`). `herdr_only_streak`
(`watchdog.rs:93`) reads the same constant. `grep -rn "herdr shows" crates`
finds no other note text. The writer, the reader and the constant are in 1
file, so a reword changes all 3 at once. A typed column needs a schema change
and a migration of the `checks` table for a risk that the constant already
removes.

Change: none.

## #397 VALID

Worth fixing: yes
Value: low
Effort: small
Reason: 3 identical constants and 2 copies of the same `LIKE` query collapse into 1 public constant and 1 helper in `workers.rs`, with no schema change.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/13.patch

Evidence: `const NO_CLAIM: &str = "No claim:"` is defined 3 times:
`crates/horch-core/src/taskledger/watchdog.rs:813`,
`crates/horch-core/src/taskledger/workers.rs:466` and
`crates/horch/src/cmd/taskledger_spawn.rs:155`. The `LIKE 'No claim:%'` query
is written twice: `watchdog::flagged` and the `told` query in
`workers::sweep_preclaim`.

The patch makes `workers::NO_CLAIM` public and adds
`workers::no_claim_flagged`. `watchdog::unclaimed_spawns`,
`watchdog::flag_unclaimed`, `workers::sweep_preclaim` and
`taskledger_spawn::mark_no_claim` use them, and the patch removes
`watchdog::flagged` and the 2 other constants. The test in
`taskledger_spawn::tests` that calls `mark_no_claim` and `sweep_preclaim` gets
2 assertions on `no_claim_flagged`. The patch compiles (`cargo build -p horch`).
The ticket Check did not finish on it before the scope change.

The typed event kind that the issue proposes first changes the `events` data
that older releases wrote. The patch does not do it.

## #398 VALID

Worth fixing: yes
Value: medium
Effort: small
Reason: An override `HORCH_SPAWN_WAIT_MS` above 120000 makes the watchdog end a `spawning` row while `horch spawn` still waits, and a 1-line cap prevents it.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/13.patch

Evidence: `LAUNCH_GRACE_S` is 120 s
(`crates/horch-core/src/taskledger/workers.rs:436`). `wait_for_start` waits
`ctx.settings.spawn_wait.unwrap_or(SPAWN_WAIT)` with no upper limit
(`crates/horch/src/cmd/spawn.rs:782`). The `WorkerStart::Waiting` branch of
`wait_for_start` only prints a warning (`spawn.rs:799-805`), so a shorter wait
is safe.

The patch adds `taskledger_spawn::registration_wait`. It returns the configured
wait or `SPAWN_WAIT`, capped at `LAUNCH_GRACE_S / 2` (60 s), and
`spawn::wait_for_start` uses it. The test
`i398_the_registration_wait_ends_before_the_launch_grace` asserts that a 600 s
override stays below the grace. The patch changes 1 line of `spawn.rs`, which
is outside Own.

## Outside my scope

- `docs/command-flow.md:144` and `docs/specs/architecture.md:498` describe
  `HORCH_SPAWN_WAIT_MS`. If the #398 patch lands, they must name the 60 s cap.
