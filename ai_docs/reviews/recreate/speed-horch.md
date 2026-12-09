# Speed review: where the finish cycle of horch loses time

Task T-132 (ticket `ai_docs/plans/recreate-review/speed/S3.md`). Run `recreate`. This report changes no code. The operator decides on the proposals.

Sources:

- `horch ledger events --run recreate` and its `--json` form (2258 events, read 2026-12-09 03:58Z).
- The ledger database, read only: `sqlite3 -readonly ~/.horch/ledger.sqlite3` (tables `events`, `checks`, `task_steps`).
- The evidence folders `~/.horch/evidence/<task id>/<worker id>/` (check logs, land logs, finish logs, file birth times).
- The worker transcripts named in `horch ledger show T-<n> --json`.
- `git log` of `fleet/recreate` and of the open task branches.
- The code at `fleet/recreate` tip 34be47730. Line numbers refer to that commit.

All times are UTC. "Verified" means that a file, a command output or a log line shows it. "Inference" means that I conclude it and no log shows it directly.

## Summary

1. The land step runs the full check again on every land, also when the tree and the base did not change. T-121, T-112 and T-110 prove it: 41.8 min of check on trees that the check step already passed.
2. Under contention each land runs the check 2 times. The first land check runs without the land lock. When another task lands meanwhile, that check is discarded and the check runs again under the lock. 5 tasks paid this: about 19 min each.
3. So a task in the serial chain paid 3 to 4 full checks (each 18 to 23 min) between "work committed" and "landed".
4. The default check limit (1200 s) is shorter than the check alone (18.3 to 23.2 min measured). 5 checks timed out. No command changes the limit of a queued or running task.
5. The watchdog reaped 4 waiting workers because their progress line started "waiting for" and not "waiting:". Only the colon form records a wait.
6. The `pr` step takes the land lock. T-115 waited 19.4 min in `pr` for the locked recheck of T-111.

## Time line

### Events per task

Each row: claim, last commit before the first finish, each finish start, each check result, land start, landed, `pr` passed. The source column names the evidence.

| Task | Claim | Last commit | Finish 1 start | Check 1 | Finish 2 start | Check 2 | Land start | Landed | pr passed |
|---|---|---|---|---|---|---|---|---|---|
| T-121 | 21:09:56 | 21:15 | 21:16:04 | 21:19:48 passed | - | - | 21:19:49 | 21:23:15 | 21:23:25 |
| T-112 | 20:36:33 | 21:19 | 21:56:07 | 22:15:32 red (flaky test) | 22:16:05 | 22:34:25 passed | 22:34:49 | 22:53:08 | 22:53:17 |
| T-115 | 20:36:35 | 21:26 | 21:56:48 | 22:16:49 timed out | 22:17:44 | 22:36:11 passed | 22:36:34 | 23:14:00 | 23:33:26 |
| T-111 | 20:36:32 | 21:19 | 21:56:24 | 22:16:25 timed out | 22:36:24 | 22:54:58 passed | 22:55:23 | 23:33:24 | 23:33:28 |
| T-109 | 20:36:25 | 21:22 | 21:59:34 | 22:19:35 timed out | not confirmed | 23:14:49 passed | 23:15:09 | 23:53:59 | 23:54:08 |
| T-113 | 20:36:29 | 23:00 | 23:14:58 | 23:31:21 red | not confirmed | 23:50:27 passed | 23:50:47 | 00:28:56 | 00:29:05 |
| T-114 | 20:36:31 | 23:20:47 | 23:50:48 | 00:10:09 passed | - | - | 00:10:31 | 00:49:42 | 00:49:51 |
| T-110 | 20:36:27 (att 1), 03:11:43 (att 2) | 00:02 | 03:14:06 | 03:34:44 passed | - | - | 03:35:15 | 03:55:19 | 03:55:28 |
| T-116 | 20:36:36 (att 1), 03:11:41 (att 2) | 23:35:09 | 00:10:23 | 00:30:24 timed out | 00:42:11 | 01:02:14 timed out | 03:50:18 (att 2) | not yet at 03:58 | - |
| T-117 | 20:36:38 (att 1), 03:11:44 (att 2) | 21:52:04 | not yet | - | - | - | - | - | - |
| T-118 | 20:36:39 (att 1), 03:11:46 (att 2) | 21:49:23 | not yet | - | - | - | - | - | - |

T-116 attempt 2 started its finish at 03:26:29. Its check passed at 03:49:43 (23.2 min).

Reaps (event `reaped`): opus-hardening-28 (T-116), opus-hardening-29 (T-117) and opus-hardening-30 (T-118) at 02:08:49 to 02:08:51. opus-domain-11 (T-110) at 02:28:27.

Evidence for each column:

- Claim, check results, land start, landed, `pr`, reap: the events of the run.
- Last commit: the author date of the last commit on the landed branch, or on the open branch for T-116, T-117 and T-118 (`git log`, local time -07:00 converted to UTC).
- Finish start: the `horch ledger finish` call in the worker transcript. The birth time of `finish-run.log` and of `1-check.log` agrees to 1 s for each first finish. For T-109 and T-113 I found no second finish call in the transcript, so that start is not confirmed.

### Minutes in each state

| Task | Claim to last commit | Commit to finish | Check step (all tries) | Sweeps | Land | pr lock wait | Commit to landed | Full checks run |
|---|---|---|---|---|---|---|---|---|
| T-121 | 5.1 | 1.1 | 3.7 | 0.0 | 3.4 | 0.2 | 8.2 | 2 |
| T-112 | 42.5 | 37.1 | 38.3 | 0.4 | 18.3 | 0.1 | 94.1 | 3 |
| T-115 | 49.4 | 30.8 | 39.4 | 0.4 | 37.4 | 19.4 | 108.0 | 4 |
| T-111 | 42.5 | 37.4 | 58.6 | 0.4 | 38.0 | 0.1 | 134.4 | 4 |
| T-109 | 45.6 | 37.6 | 75.2 | 0.3 | 38.8 | 0.1 | 152.0 | 4 |
| T-113 | 143.5 | 15.0 | 35.5 | 0.3 | 38.1 | 0.1 | 88.9 | 4 |
| T-114 | 164.3 | 30.0 | 19.4 | 0.4 | 39.2 | 0.1 | 88.9 | 3 |
| T-110 | 205.6 (att 1) | 192.1 | 20.6 | 0.5 | 20.1 | 0.1 | 233.3 | 2 |
| T-116 | 178.5 (att 1) | 35.2 | 40.1 (att 1, 2 timeouts) + 23.2 (att 2) | 0.6 | running | - | > 262.9 | 4 so far |
| T-117 | about 76 | > 366 | - | - | - | - | > 365.9 | 0 |
| T-118 | about 73 | > 369 | - | - | - | - | > 368.6 | 0 |

Notes on the table:

- "Claim to last commit" of T-113, T-114 and T-110 includes the wait for a blocker to land and the rebase after it. Each of these workers made its last commit after the rebase.
- "Commit to finish" is the wait for the land order. The orchestrator released finishes 1 at a time after the first timeouts (`ai_docs/plans/recreate/decisions.md` line 93).
- "Full checks run" counts the check step tries plus the land checks. I count 2 land checks when another task landed during the first land check. See "How each step works", step 4.
- The check alone takes 18.3 to 23.2 min: T-112 18.3, T-115 18.4, T-111 18.6, T-113 19.1, T-114 19.4, T-110 20.6, T-116 23.2 (finish start to `step_passed`).
- The land rate of the serial chain is 1 land each 19 to 20 min: 22:53, 23:14, 23:33, 23:53, 00:28, 00:49. That is 1 check under the land lock for each land.

### Where the time of commit to landed went (sum over the 8 landed tasks)

| Cause | Minutes | Evidence |
|---|---|---|
| Land check on a tree and a base that the check step already proved | 41.8 (T-121 3.4, T-112 18.3, T-110 20.1) | Answers, A1 |
| First land check discarded because another task landed during it | about 95 (5 tasks, about 19 each: T-115, T-111, T-109, T-113, T-114) | Answers, A1 |
| Check step tries that timed out at 1200 s | 60 (T-115, T-111, T-109) plus 40 for T-116 | events `step_failed ... timed out` |
| Check step tries that failed on flaky or real red | 35.8 (T-112 19.4, T-113 16.4) | events `step_failed ... red` |
| `pr` step that waited for the land lock | 19.4 (T-115) | `finish-run.log` of T-115 |
| Wait for the land order before finish | 30 to 192 per task | table above |

## How each step works

The run uses the steps `check, comment-sweep, complexity-sweep, land, pr, cleanup` (events of each task). `horch ledger finish` runs them in order and stops at the first that does not pass (`crates/horch-core/src/taskledger/finish/mod.rs:770-782`).

### Rule for a second run of a step

- A step runs again unless its row is through (passed or not applicable) and one of these is true: it has no judged tree, the land step is through (the "frozen" rule), or its judged tree equals the tree of the work folder now (`finish/mod.rs:662-677`).
- So a passed check does not run again while the worktree tree is the same. A commit after the check makes the check run again.
- After a land, new commits on the branch make the land and all later steps pending again (`finish/mod.rs:641-660`, `finish/land.rs:1166-1189`).

### 1. check

- What it runs: the check command of the task, or the default check of the run (`finish/land.rs:215-230`). It refuses an unclean work folder (`finish/land.rs:307`). It runs the command in the worktree as it is, without a rebase (`finish/land.rs:298-322`).
- Time limit: the file `<evidence>/<task id>/check-timeout-s`, else 1200 s (`finish/land.rs:23`, `finish/land.rs:42-67`). The limit is read at each check start (`finish/land.rs:259`). At the limit horch kills the process group and records "timed out" (`finish/land.rs:98-113`).
- Why: it proves the task branch before the sweeps and the land.
- What makes it run again: a new tree in the worktree (`finish/mod.rs:669-671`), or a failed or timed-out result. The log file is truncated at each run (`finish/land.rs:84`), so the log of a failed try is lost when the check runs again.

### 2. comment-sweep

- What it runs: it queues a comment-remover task and waits for it (events "T-120 queued for comment-remover"). In this run each sweep took 19 to 24 s (for example T-112 22:34:25 to 22:34:48).
- Why: ADR 0004, no comments in code.
- What makes it run again: a new tree, by the same rule as the check. I did not read `finish/comments.rs` beyond its wait (`finish/comments.rs:107`).

### 3. complexity-sweep

- What it runs: the complexity analysers on the changed files (`finish/mod.rs:804`). In this run it took 1 s or less.
- What makes it run again: a new tree.

### 4. land

- What it runs (`finish/land.rs:419-459`, then `land_stages` at `finish/land.rs:502-521`):
  1. No commits since the claim: not applicable (`finish/land.rs:427-430`).
  2. Already landed: push again if needed, no check (`finish/land.rs:443-444`, `finish/land.rs:1197-1225`).
  3. Else `rebase_and_check` (`finish/land.rs:686-708`), at most 5 tries (`finish/land.rs:21`):
     - read the run branch tip, rebase onto it (`finish/land.rs:727-728`). The rebase is a no-op when the branch already contains the tip (`finish/land.rs:760-762`);
     - run the check again, always (`finish/land.rs:729-731`);
     - only then take the land lock (`finish/land.rs:698-701`);
     - if the run branch tip is still the same, keep the lock and continue. Else rebase and check again while the lock is held (`finish/land.rs:702-705`).
  4. Fast-forward the run branch with `merge --ff-only` or a compare-and-swap `update-ref` (`finish/land.rs:771-811`), push, record `landed` (`finish/land.rs:1112-1137`).
- When `cx.tools.broker` is set, the land goes through the broker (`finish/land.rs:447-449`). That path also runs the check after each rebase (`finish/land.rs:580-589`). I did not determine which workers use the broker.
- Why: the run branch must hold only commits that passed the check on the rebased tree.
- What makes it run again: a failure (red, conflict, lock timeout after 3600 s at `finish/land.rs:17`, "moved during each of 5 checks"). New commits after a land (`finish/land.rs:1166-1189`).

### 5. pr

- What it runs: it checks the PR note, then takes the land lock and syncs the PR body (`finish/pr.rs:370-389`, the lock at `finish/pr.rs:386`).
- Why: the PR body of the run must match the run branch. The lock keeps 2 body writes apart.
- What makes it run again: the land step runs again (`finish/mod.rs:641-660`).
- Cost: the land lock is held during a locked land check (step 4). So `pr` can wait up to 1 full check. T-115 `finish-run.log` holds 38 lines "waiting for the land lock; T-111 of opus-hardening-25 (PID 85189) holds it". The notice comes each 30 s (`finish/land.rs:29`), so 38 lines is about 19 min. The `pr` row of T-115 ran from 23:14:00 to 23:33:26 (`task_steps`).

### 6. cleanup

- What it runs: it removes the worktree (`finish/mod.rs:807`). In this run 2 s.

### Detached finish and the watchdog

- In a pane, `horch ledger finish` starts a detached process. Before the start it records a wait of kind `background` with the reason "horch ledger finish runs detached" and a deadline of 3 x limit + 3600 s (`crates/horch/src/cmd/taskledger_finish.rs:143-151`). The wait kind is `detach::FINISH_WAIT = "background"` (`finish/detach.rs:7`).
- The detached process clears that wait when it ends (`taskledger_finish.rs:197-198`).

## Answers

### A1. Does the land step run the check again in all cases, or only when the base moved?

In all cases that have a check command and a commit to land. The check runs after the rebase without a condition (`finish/land.rs:729`). The rebase can be a no-op (`finish/land.rs:760-762`), and the check still runs. The only cases with no land check: no commits since the claim (`finish/land.rs:427-430`), an already landed worktree (`finish/land.rs:443-444`), and `**Check:** none` (`finish/land.rs:256-258`).

Verified in this run, same tree and same base:

| Task | Check step tree (`task_steps.judged_rev`) | Landed commit tree | Landed commit parent | Run tip at land start | Land check time |
|---|---|---|---|---|---|
| T-121 | cb78b0deb1f3 | cb78b0deb1f3 (8ec23ebed) | 57eb1496cfb1 | 57eb1496cfb1 (T-108 landed) | 3.4 min |
| T-112 | 42fb0c7371d2 | 42fb0c7371d2 (d299898a4) | first commit eca286114 has parent 8ec23ebed | 8ec23ebed (T-121 landed) | 18.3 min |
| T-110 | c5d89d109163 | c5d89d109163 (6f4eb0c48) | first commit 1011a91a5 has parent 34be47730 | 34be47730 (T-114 landed) | 20.1 min |

When the base moves during the first land check, the check runs a second time under the lock (`finish/land.rs:702-705`). Verified by order of events: T-112 landed at 22:53:08 during the land of T-115 (22:36:34 to 23:14:00). T-115 landed on parent d299898a4, the T-112 commit (`git log -1 424a22ca5` shows parent d299898a4). The same pattern holds for T-111 (T-115 landed during it), T-109 (T-111), T-113 (T-109) and T-114 (T-113). Each of those lands took 37.4 to 39.2 min, which is 2 checks.

### A2. Can the check of a queued or running task change without a new task?

- The check command: no. `tasks.land_check` is written only by the INSERT of a new task (`crates/horch-core/src/taskledger/tasks.rs:492-511`). No code updates it (`grep "land_check = \|SET.*land_check"` finds only test helpers). The run default check is set only by `horch ledger run new --check` (`crates/horch/src/cmd/taskledger.rs:2055-2057`), and a task check takes precedence over it (`finish/land.rs:216-218`).
- The time limit: only through the file. `horch ledger add --check-timeout` writes `<evidence>/<task id>/check-timeout-s` (`crates/horch/src/cmd/taskledger.rs:2232-2238`, `finish/land.rs:46-58`). `add-map`, `requeue` and `run new` have no limit flag (`--help` of each). Each check start reads the file again (`finish/land.rs:259`). So a file written by hand changes the limit of a queued or running task at its next check. This is what the orchestrator did with operator approval (`decisions.md` line 99).
- Limit files present now: 3600 for T-110, T-116, T-117 and T-118. None for T-109, T-111 to T-115 and T-121 (directory listing of `~/.horch/evidence/<task id>/`).

### A3. What counts as progress for the watchdog while `horch ledger finish` runs, and why did it reap the workers?

Progress signals, in order (`crates/horch-core/src/taskledger/watchdog.rs:335-370`):

1. a row in `worker_waits` for the worker (any kind);
2. a `horch ledger progress` or `note` call of the agent since the last check;
3. transcript growth;
4. a change of the herdr state;
5. a running screen timer.

Without any signal, the check is `no_progress`. After `stall_rounds` checks in a row (3 in this run, `runs.stall_rounds`) the verdict is `dead` and horch reaps the worker (`watchdog.rs:412-429`). Checks come each 10 min.

While a detached finish runs, the `background` wait keeps the worker alive (`taskledger_finish.rs:143-151`). Two rules can remove that protection:

- `horch ledger progress` with text that does not start with `waiting:` clears every `background` wait (`crates/horch-core/src/taskledger/workers.rs:375-380`). That includes the wait of a detached finish, because it uses the same kind (`finish/detach.rs:7`). This is an inference from the code. I found no reap in this run that it caused.
- When the detached finish ends, its wait ends too (`taskledger_finish.rs:198`). A worker that then waits for something else has no wait.

Why the 4 workers were reaped (verified, `checks` and `events` tables):

- At 01:02:52 to 01:02:54 all 4 workers recorded the same line: "waiting for the operator decision about the check time limit". The text has no colon after "waiting", so `workers.rs:376` did not record a wait. It cleared the old one.
- The workers then ended their turns. Their transcripts did not grow. The `checks` rows show `no_progress` from 01:18 on, with 1 `proxy_checkin` at 01:38 (and 01:58 for opus-domain-11), then 3 `no_progress` rows in a row. Verdict `dead` at 02:08:49 (3 workers) and 02:28:26 (opus-domain-11).
- An open QUESTION in the mailbox records a `question` wait for 7 days (`workers.rs:770-783`). The workers sent NOTE lines, not QUESTION lines (for example opus-hardening-28 at 01:02:28: "NOTE sent; waiting").

Cost: T-116 attempt 2 needed 14.8 min from claim to finish start, and T-110 attempt 2 needed 2.4 min. The respawn came 43 to 63 min after the reap (T-116 02:08:49 to 03:11:41, T-110 02:28:26 to 03:11:43). I could not determine how much of that delay was the open operator decision and how much was the reap.

### A4. Can 2 tasks that depend on each other share 1 check and 1 land?

No. The ledger has no command that lands 2 tasks with 1 check (`horch ledger --help` lists none). Each task has at most 1 worktree (`finish/mod.rs:359-362`). Each land rebases and checks 1 worktree (`finish/land.rs:502-521`).

`horch ledger worktree new --from <ref>` exists (`crates/horch-core/src/taskledger/worktree_ops.rs:88-128`). A dependent task B can start from the branch of task A. Then the land of B carries the commits of A. Inference, not tested: the later land of A still runs the check, because the land check has no condition (A1). So `--from` alone does not save a check.

The land order dependencies of this run (`decisions.md` lines 73-89) were not ledger dependencies. The tasks were all claimed at 20:36. The orchestrator held the order by messages, and the workers waited in the `running` state.

### A5. The antigravity land with no log

`decisions.md` line 9 records 3 of 3 antigravity first lands that failed. The events show the reason: "fleet/write-the-spec-recreate moved during the land; run finish again" (T-1 04:11:28, T-2 04:18:03, T-3 04:49:40 on 2026-12-07, run `write-the-spec-recreate`). This text comes from a failed compare-and-swap `update-ref` (`finish/land.rs:805-809`). The code drops the stderr of `git update-ref`, so the failure has no cause in any log. The code reads the run tip just before the swap (`finish/land.rs:773`) and holds the land lock. Inference: a moved branch is unlikely, and another `update-ref` failure is possible. The cause is not confirmed. This defect cost a second finish each time. It is not in the T-109 to T-121 window.

## Proposals

Each proposal keeps every check, or puts an equal proof in its place. "Saved" uses the time line of this run. "Op" marks a proposal that needs an operator decision.

| Rank | Id | Proposal | Saved in this run | Risk to quality | Size | Easy to reverse | Op |
|---|---|---|---|---|---|---|---|
| 1 | P1 | The land step skips its check when the rebase is a no-op and the tree equals the judged tree of the passed check step | 41.8 min wall time (T-121 3.4, T-112 18.3, T-110 20.1) | Low | Small | Yes | Yes |
| 2 | P2 | Take the land lock before the land check, so that each land runs exactly 1 land check on the final base | About 95 min of check time (5 discarded checks). Wall time: little, see text | Low | Small | Yes | Yes |
| 3 | P3 | Raise the check limit: a run-level default limit, a command to change the limit of a queued or running task, and the procedure "limit = 2 x measured Check" | 5 timeouts: about 60 min on T-115, T-111, T-109. For T-116 the 2 timeouts started the chain that ended in the reap, more than 3 h | None | Small | Yes | Yes |
| 4 | P4 | Procedure: every waiting worker writes `waiting: <what>` with the colon. The orchestrator gives that exact text. Code: treat a leading "waiting" without colon as a wait, and give the detached finish its own wait kind | 4 reaps and respawns. T-116 14.8 min re-orientation, the respawn delay not confirmed | None | Procedure: none. Code: small | Yes | No (procedure), Yes (code) |
| 5 | P5 | Procedure: put tasks that must land in a chain into 1 task, or let 1 worker do the chain | About 40 min for each merged pair (1 check step and 1 land) | Medium: a larger diff per review | None | Yes | Yes |
| 6 | P6 | Land train: when several tasks wait for the land lock, stack them, run 1 check on the top, and fast-forward all | T-111 about 20 min, T-109 about 40 min, T-114 about 20 min | Medium: the commits inside a train are not checked 1 by 1 | Large | Medium | Yes |
| 7 | P7 | The `pr` step uses its own lock, not the land lock | 19.4 min of T-115 pane time | Low | Small | Yes | No |
| 8 | P8 | Keep the stderr of `git update-ref` in the land failure text and the land log | 1 second finish for each such failure | None | Small | Yes | No |

### P1. Reuse the passed check in the land step when nothing changed

- Change: in `rebased_and_checked` (`finish/land.rs:720-740`) and in the broker path (`finish/land.rs:580-589`), skip `check_in` when 2 conditions are true: the branch already contained the run tip before the rebase (`finish/land.rs:760`), and the tree of HEAD equals `judged_rev` of the passed check step of this attempt (`finish/mod.rs:662-672` already compares trees this way). Record "check reused: tree <sha> passed at <time>" in the land log.
- Proof kept: the check ran on the same bytes. `require_clean` refuses untracked and changed files in the worktree (`finish/land.rs:281-296`), so the tree is the full input from the repository.
- Risk: a check that depends on state outside the tree (the machine, the network, the time) is not run a second time. A second run of a flaky test is not a proof, so the gate does not lose a proof. The lock-and-moved logic (`finish/land.rs:702-705`) still checks again when the base moves.
- Saved: 41.8 min in this run. It also helps P2: with P2 the first land check of a task often has the same base as its check step.
- Extension, same rule: the `recheck` step of `--verify full` can reuse a check of the same tree. This run did not use `recheck`.

### P2. Take the land lock before the land check

- Change: in `rebase_and_check` (`finish/land.rs:686-708`), take the lock first, then rebase and check. Then the base cannot move during the check, and the loop of 5 tries is no longer needed for a local land.
- Proof kept: the check runs on the final rebased tree, as now.
- Effect: each land runs 1 land check, not 2. The land rate stays 1 check per land, because the lock already serialised the second check. So the wall-time gain is small. The gain is machine time: 5 discarded checks (about 95 min) ran in parallel with the locked check. The timeouts at 1200 s show that parallel checks run near the limit.
- Risk: a task holds the lock for 1 check while it is red. The wait of the next task is then 1 check longer than now. The lock wait limit is 3600 s (`finish/land.rs:17`). The stale age is the check limit plus 10 min (`finish/land.rs:324-326`), and the larger of the holder and the waiter limits counts (`crates/horch-core/src/fsx.rs:553-559`).
- Combined with P1 and P3, this gives the shortest chain without a new mechanism: 1 check step plus 1 locked land check for each task, and 0 land checks when the base did not move.

### P3. A check limit that fits the check

- Facts: the default is 1200 s (`finish/land.rs:23`). The check alone took 18.3 to 23.2 min in this run, so the margin is below 2 min or negative. The orchestrator measured 1249 s for the `app-recreate` suite alone (`decisions.md` line 104). 5 checks timed out. The limit can change only through a hand-written file (A2).
- Change, procedure (no code): queue each task whose Check runs the full suite with `--check-timeout` of at least 2 x the measured Check. For tasks that already exist, the orchestrator writes the file, with operator approval, as on 2026-12-09.
- Change, code: `horch ledger run new --check-timeout` for a run default, and 1 command that sets the limit of a queued or running task. It calls the existing `set_check_timeout` (`finish/land.rs:46-58`). Add the flag to `add-map` too.
- Risk: none to quality. A higher limit only stops a slow check later. A check that hangs then holds a worker longer.
- Saved: the 3 timeouts at 22:16 to 22:19 each cost about 20 min of check, and the rerun. T-116 lost 2 timeouts (40 min), then waited for the operator decision, then was reaped. Its commit to now is more than 262.9 min, and T-117 and T-118 wait behind it.

### P4. A wait that the watchdog sees

- Procedure (no code, no operator decision): the orchestrator gives waiting workers the exact text `horch ledger progress "waiting: <what>"`. Workers that wait for an answer send `QUESTION:`, which records a `question` wait (`workers.rs:770-783`). Add 1 line to the orchestrator procedure.
- Code (operator decision): in `workers::progress` (`workers.rs:375-380`), treat a text that starts with "waiting" with or without the colon as a wait. Give the detached finish its own kind, for example `finish`, so that a progress line cannot clear it (`finish/detach.rs:7`, `taskledger_finish.rs:144`).
- Risk: none to quality. A wrong "waiting" line keeps a dead worker for up to 24 h (`workers.rs:377`). The pane PID check still marks a gone process dead (`watchdog.rs:336-337`).
- Saved: the 4 reaps and respawns. Re-orientation was 2.4 and 14.8 min for the 2 tasks that restarted. The respawn delay (43 to 63 min) is not confirmed as a cost of the reap.

### P5. 1 task for a chain that must land in order

- Procedure (no code): when the land order says "B after A because B calls a new function of A" (`decisions.md` lines 73-89), queue A and B as 1 task, or give 1 worker A then B in 1 worktree.
- Saved: 1 check step and 1 land for each merged pair. In this run that is about 40 min for each pair (T-115 and T-114, T-112 and T-113, T-109 and T-110).
- Risk: a larger diff for each review and each comment sweep. Fewer workers in parallel during the work phase. The check proves the same final tree.

### P6. Land train

- Change (large): when tasks wait for the land lock, the holder stacks them in queue order on the run tip, runs 1 check on the top tree and fast-forwards the run branch to the top. On red, it lands the longest green prefix or splits the train.
- Saved, from the time line: T-112, T-115, T-111 and T-109 were all in land between 22:34 and 22:55. Inference: 1 train check that starts at 22:55 lands all 4 at about 23:14, instead of 22:53 to 23:53. T-113 and T-114 then land together at about 00:29, instead of 00:28 and 00:49. These times assume a green train and a check of about 19 min.
- Risk: the commits inside the train are not checked 1 by 1. The final tree has the same proof. A red train costs more checks to find the culprit.

### P7. A separate lock for the `pr` step

- Change: `finish/pr.rs:386` takes a lock for the PR body (for example the existing `push` name at `finish/land.rs:35`), not the land lock.
- Proof kept: the PR body sync is still serialised.
- Saved: 19.4 min of T-115. This wait did not delay another task in this run: T-114 made its last commit at 23:20:47, after T-115 landed at 23:14:00 and before the `pr` step of T-115 ended.

### P8. Keep the cause of a failed swap

- Change: add `cas.stderr` to the text at `finish/land.rs:809` and write it to the land log.
- Saved: no time directly. It names the cause of the antigravity failures (A5), which cost 1 second finish each.

### Not proposed

- Skip the check step and check only in the land step. The check step finds a red task before the land lock, so P2 would then hold the lock during red checks. P1 gives most of the gain without this.
- A narrower Check per task with the full suite only in the run gate. It moves a proof later, and the run gate then finds a regression after other tasks built on it. The operator can choose it, but I do not recommend it before P1 to P3.

## What I did not examine

- The tests themselves and why they wait. S1 (parallel runner) and S2 (wait time inside the tests) own that work.
- The code of `comment-sweep`, `code-sweep` and `complexity-sweep` beyond their entry points. They cost less than 30 s per task in this run.
- The second finish start of T-109 and T-113. Their transcripts show no second call that my search matched.
- The cause of the antigravity swap failures (A5). I did not read the antigravity sandbox or reproduce the failure.
- Machine load during the parallel checks at 21:56. I have no CPU or I/O record for that time.
- The time from reap to respawn: how much of it was the open operator decision.
- T-117, T-118 and T-119, which had not reached finish at 03:58.
- Whether the comment-remover task adds any commit in other runs. In this run each sweep reported "no commit", so the check tree stayed the same.
