# Spec: the task ledger

Status: shipped in v0.3.0 as `horch ledger`. Every item of section 8 is
built. Later releases added the commands that section 6 marks as added
after v0.3.0. The trace-fixes run (`docs/specs/trace-fixes.md`) made pull
the only dispatch model: the assign command and task-text spawns are gone,
and a one-off task goes through `horch ledger task`. The task ledger is the
single record: session records live in its `session_records` table (4.12).
Schema v14 (the run-facts run) records the trail of every task, spawns
workers for startable tasks, adds opt-in auto-merge and lets a task that
makes no commit finish as `done` (4.14, 5.8).

## 1. Why

Today horch has no task model. A task is 1 free-text string on a worker's
session record. The old assign command overwrote it. Dependencies, waves,
parallelism and "is all the work done?" live only in prompts and markdown
(`MAP.md`, `STATUS.md`). Workers have no heartbeat, the ledger has no PID,
and the orchestrator pushes every task into a pane by typing.

The task ledger changes the direction of work:

- The orchestrator only **queues** tasks into the ledger and spawns workers.
- A worker **claims** a task from the ledger when it starts.
- Every worker reports through the ledger: claim, progress, land, done.
- `horch tell` stays for questions and answers. It is not how tasks are
  created, assigned, reported or counted.

Orchestrators and workers both use 1 CLI: `horch ledger ...` (section 6).

The goal behind it: the operator talks with the orchestrator about new
ideas. A vetted idea becomes a spec and tickets, and its tickets join the
queue. Meanwhile workers take tasks from the queue, eager to finish them,
and rigid about the finish: no task ends until its work has passed the
sweeps, landed on the run branch, appeared in the run's pull request, and
its worktree is gone from disk without losing a commit (section 5.5).

## 2. Where the database lives

One SQLite file for every project on the machine:

| OS | path |
|---|---|
| Linux | `~/.horch/ledger.sqlite3` |
| macOS | `~/.horch/ledger.sqlite3` |
| Windows | `%USERPROFILE%\.horch\ledger.sqlite3` |

- `~` is `$HOME`, or `%USERPROFILE%` on Windows (`Paths::home`).
- `$HORCH_LEDGER_DB` overrides the path. Tests use it.
- The same place on every OS, so a human or an agent can find it without
  knowing XDG rules.
- Opened in WAL mode with a busy timeout of 30 s (`store::BUSY_TIMEOUT`).
  A claim or a checkin holds the lock for milliseconds, so 30 s gives room
  for many workers at once on a slow disk. Every write that reads
  first (claim, reap, land) uses `BEGIN IMMEDIATE`, so 2 workers can never
  claim the same task. `horch spawn` waits 5 min and the steps of
  `horch ledger finish` 10 min (`Settings::ledger_wait`), because they lose
  a started worker or the result of a long check when they give up.
- The file must be on a local disk. SQLite locking is not safe on a
  network share.
- `PRAGMA user_version` holds the schema version, and `PRAGMA application_id`
  the lowest schema version of a horch that can use the file
  ([ADR 0297](../adr/0297-an-older-horch-keeps-its-ledger-and-a-fleet-runs-from-the-folder-of-its-build.md)).
  horch migrates forward on open. `horch ledger step-back` sets it 1 version back and keeps every
  row ([ADR 0274](../adr/0274-the-ledger-can-go-1-schema-back.md)).

All timestamps are RFC 3339 UTC text, taken from the writer's clock at the
moment of the write ("now"). All ids are UUID text unless stated.

## 3. Tables at a glance

```
projects ─< runs ─< tasks ─< task_deps
                      │  └─< task_files
                      ├─< workers ─< checks
                      │      └─< stops
                      ├─< worktrees
                      ├─< task_steps
                      ├─< run_gates
                      ├─< outbox
                      └─< events
session_records (1 per worker session record)
```

| table | 1 row is | written by |
|---|---|---|
| `projects` | 1 repository on this machine | horch |
| `runs` | 1 fleet session (1 orchestrator) | `horch fleet` |
| `tasks` | 1 unit of work (1 ticket file) | orchestrator |
| `task_deps` | "task A waits for task B" | orchestrator |
| `task_files` | 1 file a task owns or must not touch | orchestrator |
| `workers` | 1 worker process life: 1 PID, 1 session, at most 1 task | spawn, `horch worker`, the agent |
| `checks` | 1 orchestrator progress check of 1 worker | the watchdog (section 5.3) |
| `stops` | 1 signal sent to 1 exact PID | `horch ledger stop` |
| `worktrees` | 1 git worktree, from create to deleted from disk | `horch ledger worktree ...` |
| `events` | 1 line of history (note, question, claim, land ...) | everyone |
| `task_steps` | 1 finish step of 1 attempt, with its evidence | `horch ledger finish` |
| `run_gates` | 1 whole-run check on 1 run-branch tip | `horch ledger run gate` |
| `outbox` | 1 wake for the orchestrator, written with the change that causes it | the ledger change; drained by the watchdog |
| `session_records` | 1 worker session record (history, skills, routing, phase) | the spawn service, `horch note`, `horch done` |

A worker never stays alive after its task. So 1 `workers` row is also
"1 attempt at 1 task". When a worker dies and the task is retried, the old
row ends `incomplete` and a **new** row (new PID, new session) points at
the same task. That is the "new ledger entry for the new worker".

## 4. The tables, field by field

### 4.1 `projects`

| field | type | used for |
|---|---|---|
| `project_id` | TEXT PK | key for everything below |
| `root` | TEXT UNIQUE | absolute repo path. `horch` finds the project from the current directory by this. |
| `created_at` | TEXT | audit |

### 4.2 `runs`

1 row per `horch fleet` session. Groups tasks so "is this run done?" has an
answer.

| field | type | used for |
|---|---|---|
| `run_id` | TEXT PK | key |
| `project_id` | TEXT FK | which repo |
| `slug` | TEXT | human name, e.g. `design-skills`; matches `ai_docs/plans/<slug>/` |
| `orchestrator_worker_id` | TEXT FK workers | the orchestrator's own process row (it has a PID and session too) |
| `workspace_id` | TEXT | the herdr workspace; scopes panes |
| `base_branch` | TEXT | the repository's main branch, e.g. `main`. The run branch starts from it and the run's PR targets it. |
| `run_branch` | TEXT | the integration branch the orchestrator creates for the run, e.g. `fleet/<slug>`. Every task lands here. |
| `remote` | TEXT NULL | the git remote the run branch is pushed to, e.g. `origin`. `run new --remote <name>` takes only a configured remote name. NULL makes a local-only run: no push and no PR ([ADR 0222](../adr/0222-a-run-with-no-remote-never-pushes.md)). `run new --no-push` stores NULL even when `origin` exists and drops the `pr` finish step; a repository with no `origin` gets NULL too. |
| `pr_number`, `pr_url` | INTEGER NULL, TEXT NULL | the 1 pull request from `run_branch` into `base_branch`. Created by the first task that lands; updated by every later one. |
| `finish_steps` | TEXT (JSON array) | the ordered finish pipeline every task of the run runs (section 5.5). Default: `["check", "comment-sweep", "code-sweep", "complexity-sweep", "recheck", "land", "pr", "cleanup"]`. |
| `check_every_s` | INTEGER | progress check interval. Default 600 (10 min). |
| `stall_rounds` | INTEGER | checks in a row without progress before a worker is declared dead. Default 3. |
| `heartbeat_every_s` | INTEGER | how often `horch worker` writes `last_checkin_at`. Default 30. |
| `heartbeat_stale_s` | INTEGER | a checkin older than this is "missed". Default 120. |
| `timer_tolerance_s` | INTEGER | slack when comparing a screen timer with the clock. Default 60. |
| `watchdog_pid`, `watchdog_started` | INTEGER NULL | the watchdog process, so it can be checked and stopped exactly |
| `watchdog_checkin_at` | TEXT NULL | the watchdog's own heartbeat (section 10) |
| `status` | TEXT | `active`, `done`, `abandoned` |
| `started_at`, `ended_at` | TEXT | audit |
| `title` | TEXT NULL | `run new --title`: the title of the run's pull request (5.5). Added by schema v11. |
| `default_check` | TEXT NULL | `run new --check`: the check of every task that names none (5.5) |
| `pr_declined_reason` | TEXT NULL | `run close --pr-declined "<reason>"` |
| `orchestrator_stopped_at` | TEXT NULL | a deliberate stop (`horch fleet stop`, `run close`): no respawn after it. An orchestrator launch clears it. |
| `orchestrator_respawns`, `last_respawn_at` | INTEGER, TEXT NULL | the respawn guard: at most 1 in 10 min and 3 in a run (section 9) |
| `max_attempts` | INTEGER | the failed attempts that hold a task (5.7). Default 3. |
| `watchdog_version`, `watchdog_exe` | TEXT NULL | the version and binary of the running watchdog |
| `auto_spawn_paused`, `auto_spawn_paused_reason`, `auto_merge`, `merge_method`, `pr_merged_at`, `pr_merge_commit` | | see 4.14 |
| `origin`, `import_raw_id` | TEXT, INTEGER NULL | `native` or `import`, and the `import_raw` row of an imported row |

A workspace holds at most 1 active run that is not a solo run
(`solo-<title>`): `run new` refuses a 2nd. `run new` in a herdr pane
sets `workspace_id`.

An orchestrator claims a run: it sets `workspace_id` to its own workspace,
clears `orchestrator_stopped_at` and records its own process in the
orchestrator row. A run moves to another workspace only when its orchestrator
is gone ([ADR 0230](../adr/0230-a-run-changes-hands-only-when-its-orchestrator-is-provably-gone.md)).
There are 3 ways to claim:

1. A launch takes the active run of its own workspace that is not a solo run,
   else the run of the session that it resumes, else the only active run that
   is not a solo run. When more than 1 is left it takes none, and prints each
   run whose orchestrator is gone with the claim command. It refuses when a run
   of its workspace, solo or not, has an orchestrator in another pane that is
   live or cannot be judged.
2. `horch ledger run claim <slug>` in an orchestrator pane. It refuses with the
   evidence when the orchestrator of the run is live or cannot be judged. When
   it cannot be judged, the operator can say that it is gone with
   `--operator-says-gone`. The flag never takes a run from a live orchestrator.
3. A ledger command or `horch spawn` that changes a run, in an orchestrator
   pane, claims the run when its orchestrator is gone, and prints 1 line. These
   claim: `add`, `add-map`, `task`, `fallback`, `cancel`, `unblock`, `hold`,
   `requeue`, `set-check`, `refresh`, `waive`, `stop`, `reap`, `reopen`,
   `run close`, `run gate` and `worker new`. A read never claims and never
   writes a workspace. A worker pane never claims.

After a claim the new orchestrator gets 1 digest: the undelivered outbox rows
of the run, the unread ledger notices of the run in the old mailbox, and the
ledger questions that were read there and are still open. The digest has the
counts, each question and block that still holds in full, the 5 newest other
notices that still hold, and the command
`horch ledger run notices <slug> --since <time>` that lists all of them. Each
question with a closing command is also an open question in the new mailbox, and
its record in the old one is removed. The list of tasks that can start is the
list at the time of the claim. Mail of workers and of other runs stays where it
is.

The thresholds sit on the run, not in code, so every verdict in `checks`
can be explained from the row it was made with.

### 4.3 `tasks`

Written by the orchestrator with `horch ledger add`. The ticket file is the
contract; the row is the routing and state around it.

| field | type | used for |
|---|---|---|
| `task_id` | TEXT PK | key. Short form `T-<n>` per run for humans (`seq`). |
| `run_id` | TEXT FK | which run |
| `seq` | INTEGER | `T-1`, `T-2` ... in the order added |
| `title` | TEXT | 1 line, for `ledger status` |
| `issue_url` | TEXT NULL | the tracker issue of the ticket, when it was published. The run's PR names it ("Closes #n"). |
| `spec_ref` | TEXT NULL | the spec the ticket came from (issue URL or path), so the orchestrator can trace a task back to the idea |
| `task_file` | TEXT | path of the ticket the spec/ticket writer made, e.g. `ai_docs/plans/x/tickets/03-parser.md`. The claiming worker reads this file and nothing else for its instructions. |
| `primary_persona` | TEXT | teammate name, e.g. `sonnet-feature`. **Only a worker of this persona may claim the task.** |
| `fallback_persona` | TEXT NULL | the teammate to use when the primary cannot run (quota refused, harness missing) or failed 2 attempts (5.4). |
| `claimable_by` | TEXT | the persona allowed to claim **now**. Starts as `primary_persona`. It moves to `fallback_persona` when the orchestrator runs `ledger fallback <task> "<reason>"`, and when horch requeues the task after 2 failed attempts of the same persona (5.4). |
| `fallback_reason` | TEXT NULL | why `claimable_by` moved to the fallback |
| `phase` | TEXT NULL | `research`, `plan`, `implementation`, `validation`; passed to the spawn |
| `parallel` | INTEGER 0/1 | 1: may run at the same time as other tasks. 0: runs alone - no other task of the run may be `running` while it runs. |
| `priority` | INTEGER | lower runs first among claimable tasks. Default 100. A requeued task gets its old priority minus 1000, so a retry goes first. |
| `wave` | INTEGER NULL | copied from `MAP.md`, for display only. Order comes from `task_deps`. |
| `worktree_mode` | TEXT | `shared` (shared-checkout mode, `add --shared`), `worktree` (own branch and worktree) or `group` (1 worktree with the other tasks of `worktree_group`) |
| `worktree_group` | TEXT NULL | the group whose worktree the task shares. Set exactly when `worktree_mode` is `group`. Added by schema v15 ([ADR 0240](../adr/0240-disjoint-tasks-share-a-worktree-with-isolated-index-commits-and-group-close.md)). |
| `land_check` | TEXT NULL | the gate command the `check`, `recheck` and `land` finish steps run, e.g. `cargo test -p horch-core` |
| `status` | TEXT | see below |
| `attempts` | INTEGER | how many `workers` rows have claimed it. Starts 0. |
| `current_worker_id` | TEXT NULL FK | the worker that holds it now |
| `summary` | TEXT NULL | the final `done` summary of the attempt that finished it |
| `skills` | TEXT | JSON array of 0 to 3 skill ids from the ticket's `**Skills:**` line or `add --skill`. The claim prints them as `LOAD FIRST`, and the skill bundle of the spawned worker holds them. Default `[]`. Added by schema v10. |
| `category` | TEXT NULL | 1 of the 16 category words (`godot`, `unreal`, `blender`, `apple`, `video`, `ddd`, `rust`, `backend`, `web`, `design`, `art`, `game-design`, `audio`, `product`, `fleet`, `general`), from the ticket's `**Category:**` line. A CHECK constraint holds the list. Added by schema v13 ([ADR 0225](../adr/0225-skills-and-teammates-use-a-closed-category-axis.md)). |
| `held_reason` | TEXT NULL | why a `queued` task does not start (5.7). NULL: not held. |
| `attempt_floor` | INTEGER | the attempt count at the last `requeue`, so the task gets the attempt limit anew (5.7) |
| `kind` | TEXT | `work` or `review` |
| `parent_task_id` | TEXT NULL FK | the task that a review or an error report is for (5.9) |
| `work_kind` | TEXT NULL | the ticket field `Kind`: `feature`, `quality`, `refactor`, `security`, `docs` or `report` |
| `review_mode` | TEXT NULL | `none`, `light` or `full`, from `Review` |
| `ticket_snapshot`, `ticket_sha` | TEXT NULL | the ticket text that the claim prints, and its sha256 |
| `check_none` | INTEGER 0/1 | 1: the ticket says `Check: none` |
| `supersedes_task_id` | TEXT NULL FK | the task that this task replaces (4.14) |
| `origin`, `import_raw_id` | TEXT, INTEGER NULL | as in `runs` |
| `created_at`, `updated_at`, `finished_at` | TEXT | audit |

`tasks.status`:

| value | meaning | set by |
|---|---|---|
| `queued` | waiting for a worker | `ledger add`, reap |
| `running` | a worker claimed it | `ledger claim` |
| `landing` | the worker ran `ledger finish`; the finish steps are running | `ledger finish` |
| `done` | every finish step passed, summary in | `ledger done` |
| `cancelled` | the orchestrator dropped it | `ledger cancel` |

"Held" is not a status either: a held task is `queued` with a `held_reason`
(5.7, [ADR 0221](../adr/0221-operator-holds-and-workflow-gates-use-held-reason-prefixes.md)). "Blocked" is not stored. A task is **claimable** when all
of these hold: `status = queued`, `held_reason` is NULL, every `task_deps.blocked_by` task is `done`, it is not
`parallel = 0` with another task running, no running task is `parallel = 0`,
and no running task owns a file this task owns (`task_files`).

### 4.4 `task_deps`

| field | type | used for |
|---|---|---|
| `task_id` | TEXT FK | the task that waits |
| `blocked_by` | TEXT FK | the task it waits for |

PK (`task_id`, `blocked_by`). `ledger add` refuses a cycle.

### 4.5 `task_files`

| field | type | used for |
|---|---|---|
| `task_id` | TEXT FK | the task |
| `path` | TEXT | repo-relative file or directory |
| `mode` | TEXT | `own` or `do_not_touch` |

Used 2 ways: the claim refuses a task whose `own` files a running task
already owns (so 2 workers never edit 1 file), and `ledger plan-workers`
counts how many tasks can run at once.

### 4.6 `workers`

1 row per worker process life. Also used for the orchestrator itself.

**Identity (written at spawn and start, never changed after):**

| field | type | used for |
|---|---|---|
| `worker_id` | TEXT PK | key; also passed to the agent as `HORCH_WORKER_ID` |
| `run_id` | TEXT FK | which run |
| `kind` | TEXT | `worker` or `orchestrator` |
| `persona` | TEXT | teammate name. The claim only matches tasks whose `claimable_by` equals this. |
| `role` | TEXT | herdr role, e.g. `sonnet-feature-3`; the `horch tell` address |
| `harness`, `model`, `effort` | TEXT | what actually ran (after routing) |
| `host` | TEXT | hostname. A PID only means something on this host; `stop` refuses on another host. |
| `workspace_id`, `pane_id` | TEXT | the herdr pane (public id, e.g. `w19:p3`). Used only to close that 1 pane. |
| `supervisor_pid` | INTEGER | PID of `horch worker`, the process the pane runs. Written by `horch worker` at start. |
| `supervisor_started` | INTEGER | its OS start time (`procid::start_time`). With the PID, names exactly 1 process. |
| `agent_pid` | INTEGER NULL | PID of the agent CLI child (`claude`, `codex` ...). Written by `horch worker` right after it starts the child. |
| `agent_started` | INTEGER NULL | the agent's start time |
| `previous_worker_id` | TEXT NULL FK | the dead worker this one replaces (same task). The claim uses it to hand over transcript and worktree. |
| `resumed_from_session` | TEXT NULL | set when spawned with `--resume`; the session it continues |
| `legacy_record_id` | TEXT NULL | the session record that the row came from, or that names it |
| `handoff_path` | TEXT NULL | the handoff file of `horch ledger handoff` |
| `target_task_id` | TEXT NULL FK | the task that the spawn was made for |
| `backend` | TEXT | `herdr` or `hc` |
| `controller_worker_id`, `brief_path`, `requested_persona`, `substituted_from`, `substitution_reason` | TEXT NULL | see 4.14 |
| `origin`, `import_raw_id` | TEXT, INTEGER NULL | as in `runs` |

**Session (written by the worker):**

| field | type | used for |
|---|---|---|
| `session_id` | TEXT NULL | the agent's session id. Written by `horch worker` as soon as it is known (minted for Claude and pi, discovered for Codex and others). Used for `horch spawn --resume`. |
| `transcript_path` | TEXT NULL | the session's transcript file (e.g. `~/.claude/projects/.../<session>.jsonl`, a Codex rollout). Read by the watchdog for growth, and handed to a replacement worker. |

**Liveness (written all the time):**

| field | type | used for |
|---|---|---|
| `last_checkin_at` | TEXT | **heartbeat.** `horch worker` writes "now" every `heartbeat_every_s` while its agent child runs. It proves the process lives. It does not prove progress. |
| `last_progress_at` | TEXT NULL | the last time progress was seen: the agent's own `ledger progress`/`note` call, or a proxy checkin the watchdog wrote for it (section 5.3). |
| `last_progress_source` | TEXT NULL | `agent`, `transcript`, `herdr_state`, `screen_timer` - why `last_progress_at` moved |
| `stall_rounds` | INTEGER | checks in a row with no progress. Reset to 0 on any progress. At `runs.stall_rounds` the worker is dead. |

**Task and outcome:**

| field | type | used for |
|---|---|---|
| `task_id` | TEXT NULL FK | the task this worker claimed. NULL until claim, and NULL for a worker that found none. |
| `attempt` | INTEGER NULL | `tasks.attempts` at claim time: 1 for the first try, 2 for the first replacement ... |
| `status` | TEXT | see below |
| `exit_code` | INTEGER NULL | the agent's exit code |
| `end_reason` | TEXT NULL | 1 line: `done`, `no task for persona sonnet-feature`, `dead: 3 rounds without progress`, `stopped by orchestrator: <reason>` ... |
| `summary` | TEXT NULL | the `ledger done` summary, or the reaper's note for an incomplete attempt |
| `spawned_at`, `started_at`, `claimed_at`, `ended_at` | TEXT | audit, and the watchdog's grace period after spawn |

`workers.status`:

| value | meaning |
|---|---|
| `spawning` | spawn wrote the row; the pane is opening |
| `starting` | `horch worker` runs and wrote its PID; the agent is starting |
| `claiming` | the agent is up and looks for a task |
| `working` | it holds a task |
| `done` | finished its task, ran `ledger done`, exited |
| `no_task` | found nothing to claim, told the orchestrator, exited |
| `incomplete` | died or was declared dead while it held a task; the task was requeued |
| `stopped` | the orchestrator stopped it on purpose (`ledger stop`) |
| `launch_failed` | never got as far as `starting` |

A partial unique index allows at most 1 `working` row per `task_id`.

### 4.7 `checks`

1 row per progress check of 1 working worker, every `check_every_s`.
This is the evidence trail behind "this worker is dead".

| field | type | used for |
|---|---|---|
| `check_id` | INTEGER PK | key, in order |
| `worker_id` | TEXT FK | who was checked |
| `at` | TEXT | when |
| `elapsed_s` | INTEGER | seconds since this worker's previous check |
| `checkin_age_s` | INTEGER | now minus `last_checkin_at` |
| `pid_alive` | INTEGER 0/1 | `procid::alive(agent_pid, agent_started)` |
| `herdr_status` | TEXT | herdr's agent status: `working`, `idle`, `blocked`, `done`, `unknown` |
| `herdr_seq` | INTEGER NULL | herdr's `state_change_seq` for the pane. A change since the last check is progress. |
| `transcript_bytes` | INTEGER NULL | size of `transcript_path` |
| `transcript_mtime` | TEXT NULL | its last write |
| `screen_timer_s` | INTEGER NULL | the "thinking / working for Nm" timer read from the pane, in seconds, if the harness shows one |
| `timer_delta_s` | INTEGER NULL | `screen_timer_s` minus the previous check's value |
| `verdict` | TEXT | `progress`, `proxy_checkin`, `suspect`, `no_progress`, `dead` |
| `round` | INTEGER | `workers.stall_rounds` after this check |
| `note` | TEXT | 1 line: which signal decided |

### 4.8 `stops`

Every signal and pane close goes through `horch ledger stop`, and every one
leaves a row. There is no other kill path (section 7).

| field | type | used for |
|---|---|---|
| `stop_id` | INTEGER PK | key |
| `worker_id` | TEXT FK | the worker stopped |
| `requested_by` | TEXT | `orchestrator`, `watchdog`, `self` (a `no_task` worker) |
| `reason` | TEXT | why |
| `target` | TEXT | `agent`, `supervisor` or `pane` |
| `pid` | INTEGER NULL | the exact PID signalled (from the `workers` row, never typed in) |
| `pid_started` | INTEGER NULL | the start time it had to match |
| `signal` | TEXT NULL | `TERM` or `KILL`; NULL for a pane close |
| `pane_id` | TEXT NULL | the exact pane closed |
| `result` | TEXT | `sent`, `already_gone`, `not_same_process` (the PID now belongs to another program: nothing sent), `refused_other_host`, `pane_closed`, `error` |
| `at` | TEXT | when |

### 4.9 `worktrees`

Replaces the JSON claim registry (`<state>/worktrees/<repo-hash>.json`).
A row lives from `git worktree add` to the moment the folder is gone from
disk.

Each command that makes, moves or drops a worktree runs git with no
transaction: `worktree new`, `worktree scratch`, `worktree drop`, and
`horch spawn` when it makes the worktree of a task or removes it after a failed
launch. The command writes an intent to `reason` first: a JSON object with the
key `horch_intent` (`create`, `move` or `drop`). Then it runs git, and then it
writes the result and removes the intent. It holds a lock file for that
worktree the whole time. When the command dies, the lock is free and the intent
stays. The next `worktree new`, `worktree scratch` or `worktree drop` in the
run, or the next claim or spawn of that task, finishes or undoes it, and no
commit and no changed file is lost
([ADR 0288](../adr/0288-git-runs-outside-the-write-transaction-of-the-ledger.md)).

`cancel` sets the worktree of the task to `abandoned`. After it stopped the
worker, it removes the worktree and its branch when nothing was made there and
no process uses it, and the row becomes `cleaned`. Else the folder stays for
`horch worktree triage`. This removal holds the lock and writes no intent
([ADR 0089](../adr/0089-ledger-git-calls-never-force.md)).

| field | type | used for |
|---|---|---|
| `worktree_id` | TEXT PK | key |
| `task_id` | TEXT FK | the task it serves. Survives a worker's death. |
| `worker_id` | TEXT FK | the worker that holds it now. A replacement worker takes it over. |
| `repo_root` | TEXT | main checkout |
| `path` | TEXT UNIQUE | `<repo>/.worktrees/<task-seq>-<name>`. The only path cleanup will ever delete. |
| `branch` | TEXT | the unit branch |
| `base` | TEXT | the branch it lands on |
| `base_commit` | TEXT | where it started |
| `status` | TEXT | `open`, `landing`, `landed`, `cleanup_failed`, `cleaned`, `unlanded`, `abandoned`, `archived`, `trashed` |
| `landed_commit` | TEXT NULL | the base tip after the fast-forward |
| `check_output_path` | TEXT NULL | the gate's log, for a red gate |
| `bytes_on_disk` | INTEGER NULL | measured just before removal |
| `bytes`, `bytes_measured_at` | INTEGER NULL, TEXT NULL | the size that triage measured, and when |
| `archive_ref` | TEXT NULL | the ref that keeps the commits of an archived worktree |
| `decision`, `decided_at` | TEXT NULL | the triage decision: `LAND`, `PR`, `FINISH`, `ARCHIVE`, `KEEP` or `DELETE` |
| `bytes_freed` | INTEGER NULL | what a triage removal freed |
| `origin`, `import_raw_id` | TEXT, INTEGER NULL | as in `runs` |
| `created_at`, `landed_at`, `cleaned_at` | TEXT | audit |
| `reason` | TEXT NULL | why `unlanded`, `cleanup_failed` or `abandoned`, or the intent of a command that runs git now |
| `group_name` | TEXT NULL | the group that shares this worktree, at `<repo>/.worktrees/G-<group>`. `task_id` and `worker_id` are then NULL: the members are in `worktree_group_tasks`. Added by schema v15. |

Schema v15 adds 2 tables for a shared worktree:

- `worktree_group_tasks`: 1 row for each member task of a group worktree, with
  its `worker_id`, its `start_commit`, its `member_status` (`active`, `ready`,
  `landed` or `cancelled`) and `ready_at`.
- `task_commits`: the commits of a task, by `task_id` and `commit_sha`, with
  the `worker_id` and `committed_at`.

### 4.10 `events`

Append-only history: the readable story of a run. Messages still travel
by `horch tell`, but a question, a block and an answer are also written
here, so `ledger status` shows them.

| field | type | used for |
|---|---|---|
| `event_id` | INTEGER PK | order |
| `at` | TEXT | when |
| `run_id`, `task_id`, `worker_id` | TEXT NULL | what it is about |
| `actor` | TEXT | `orchestrator`, `worker`, `supervisor`, `watchdog`, `horch` |
| `kind` | TEXT | `added`, `step_started`, `step_passed`, `step_failed`, `pr_updated`, `claimed`, `no_task`, `progress`, `note`, `question`, `blocked`, `answered`, `fallback`, `land_started`, `land_red`, `landed`, `cleaned`, `cleanup_failed`, `done`, `reaped`, `requeued`, `stopped`, `session`, `cancelled` |
| `text` | TEXT | 1 STE sentence or more |

### 4.11 `task_steps`

1 row per finish step per attempt. A worker cannot skip a step, run them
out of order, or mark one passed by saying so: horch checks the evidence.

| field | type | used for |
|---|---|---|
| `task_id`, `worker_id` | TEXT FK | the task and the attempt |
| `seq` | INTEGER | position in `runs.finish_steps`, from 1 |
| `name` | TEXT | `check`, `comment-sweep`, `code-sweep`, `complexity-sweep`, `recheck`, `land`, `pr`, `cleanup` |
| `status` | TEXT | `pending`, `running`, `passed`, `failed`, `not_applicable` |
| `rounds` | INTEGER | how many times the step ran: a sweep runs, the worker fixes, the sweep runs again |
| `evidence_path` | TEXT NULL | the report, the analysis JSON or the check log that proves the result |
| `verdict` | TEXT NULL | the parsed result, e.g. `PASS`, `WARN`, `0 violations`, `exit 0` |
| `review_task_ids` | TEXT NULL (JSON array) | for `code-sweep`: the reviewer tasks it queued (5.5 step 2); for `comment-sweep`: its 1 task |
| `started_at`, `ended_at` | TEXT | audit |
| `note` | TEXT NULL | why `failed` or `not_applicable` |
| `judged_rev` | TEXT NULL | the tree that the step judged ([ADR 0088](../adr/0088-finish-keeps-a-passed-step-while-its-tree-stands-and-lands-by-fast-forward-under-a-lock.md)) |
| `answers_path` | TEXT NULL | the `answers.md` of a code-sweep round |

PK (`task_id`, `worker_id`, `seq`). `not_applicable` is set only by horch,
from facts (for example: the diff has no file in a language
`complexity-sweep` reads), never by the worker.

### 4.12 `session_records`

1 row per worker session record. Schema v7 added it (trace-fixes ticket 29).
Before v7, session records lived in 1 JSON file per project
(`<state>/<project>.json`). horch no longer writes that file.

```sql
CREATE TABLE session_records (
    record_id TEXT PRIMARY KEY,
    worker_id TEXT,
    project_root TEXT NOT NULL,
    slug TEXT NOT NULL,
    record_json TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX session_records_by_slug ON session_records(slug);
```

- Why a whole-record column: a session record holds fields that `workers`
  rows do not hold (history, skills, routing, compact window, phase,
  workdir, task text). `record_json` keeps every field, so every reader of
  the session store works unchanged. Worker rows win over `record_json` for
  the fields they hold.
- `worker_id` is set on each write when a worker row has that id or names
  the record in `legacy_record_id`. It has no foreign key: a record can
  exist before its worker row.
- Each write is 1 immediate transaction: read the project's rows, apply the
  change, write the project's rows again.
- An old JSON session ledger is read only. A record that only the JSON file
  holds moves into the table at the next write. `horch ledger import` copies
  every old record into the table once (`INSERT OR IGNORE` by `record_id`).
- When `HORCH_STATE_DIR` moves the state dir (tests, smoke runs), the
  records go to `<state root>/ledger.sqlite3` instead of the task ledger.

### 4.13 `run_gates` and `outbox`

- `run_gates`: `gate_id`, `run_id`, `tip_sha`, `command`, `exit_code`, `log_path`,
  `started_at`, `ended_at`. `horch ledger run gate` writes 1 row per gate.
  `run close` needs a passing row for the current run-branch tip.
- `outbox`: `id`, `run_id`, `event`, `key` (unique), `text`, `created_at`,
  `delivered_at`. `event` is `startable`, `settled`, `reaped`, `held`,
  `cancelled`, `reviews-in`, `no-task`, `unclaimed-spawn`,
  `orchestrator-respawned` or `question`. The key dedups a wake. Every
  watchdog pass (30 s) moves undelivered rows into durable mail. A row gets
  `delivered_at` when its mail is in the mailbox of a live orchestrator or was
  acknowledged. A row that a digest replaced gets the mark of that digest, a
  time with nanoseconds. A failed send leaves the row undelivered. Schema v14
added `dropped_at`: a heartbeat that the ledger drops before it is sent
gets `dropped_at = now` and stays in the table. Delivery, the notice list
and the repeat check skip a row with `dropped_at`.

### 4.14 Schema v14: the trail, waits, states, searches and merges

Schema v14 moves forward from v13 and changes no earlier migration
([ADR 0092](../adr/0092-ledger-schema-migrates-forward-from-a-frozen-version-1-and-takes-its-status-words-from-the-model-enums.md)).
A run that began before v14 has no rows in the new tables and `NULL` in the
new columns. Every reader prints `not recorded`, or `"recorded": false` in
JSON, for it. It never guesses a value.
([ADR 0232](../adr/0232-inter-agent-messages-and-artifacts-are-durable-task-ledger-records.md)
holds the rule on message text.)

| table or column | holds |
|---|---|
| `events.mail_id`, `from_role`, `to_role`, `ref_path` | the 8-character id of the mail, the sender and receiver roles, and the evidence file of a spooled message. `events.text` holds the whole text. |
| `run_files` | 1 file of the trail: `kind` (`brief`, `spec`, `map`, `ticket`, `decisions`, `report`, `handoff`, `review_notes`, `findings`, `answers`, `pr_note`, `spawn_brief`, `message_spool`, `other`), `original_path`, `evidence_path`, `sha256`. The evidence folder is `evidence/` next to the ledger file. |
| `task_waits` | 1 span of 1 wait reason of 1 queued task: `held`, `blocked_by`, `exclusive`, `shared_checkout`, `own_overlap`, `worker_on_its_way`, `spawn_refused`, `no_worker_spawned`. A `spawn_refused` span has a `sub_reason` (5.8). A new span starts only when the reason changes. |
| `run_states` | 1 span of 1 run state: `working`, `waiting_on_operator`, `waiting_on_orchestrator`, `waiting_on_capacity`, `waiting_on_dependency`, `finished_but_not_closed`. |
| `task_conflicts`, `task_changed_files` | the files of a landing conflict, and the files that a task changed. |
| `compactions` | 1 context compaction of 1 worker, with its outcome (`requested`, `ready`, `completed`, `failed`, `refused`) and its handoff evidence path. |
| `searches`, `search_hits` | 1 skill or teammate search and its ranked results. A `searches` row has the number of query terms and the SHA-256 hash of the query. No table holds the query text. |
| `run_merges` | 1 attempt of `horch ledger run merge`: the PR number and tip, the `outcome` (`merged`, `blocked`, `dry_run_ready`, `dry_run_blocked`, `failed`), the verdict of each condition and the merge commit. |
| `runs.auto_spawn_paused`, `auto_spawn_paused_reason` | the pause of automatic spawning (5.8). |
| `runs.auto_merge`, `merge_method`, `pr_merged_at`, `pr_merge_commit` | the opt-in of auto-merge, its method, and the merge of the run PR (5.8). |
| `workers.controller_worker_id`, `brief_path`, `requested_persona`, `substituted_from`, `substitution_reason` | the controller of a sub-worker, the spawn brief file, and a persona that routing replaced. |
| `tasks.supersedes_task_id` | the task that this task replaces. |
| `task_steps.answers_path` | the `answers.md` of a code-sweep round. |

The fixed 5-pane `orchestration` recipe (`orchestration-orchestrator` and
`orchestration-worker`) runs without a task ledger. Its messages are outside
the file-and-event trail of this section.

### 4.15 Schema v16: gates, review loops and schema moves

Schema v16 adds 3 tables and the polling indexes
([ADR 0092](../adr/0092-ledger-schema-migrates-forward-from-a-frozen-version-1-and-takes-its-status-words-from-the-model-enums.md)).

`task_gates`: 1 row for a gate with a default answer (5.7). A gate without a
default has no row.

| field | type | used for |
|---|---|---|
| `task_id` | TEXT PK | the held task |
| `default_ans` | TEXT | `yes` or `no` |
| `timeout_s` | INTEGER | 5 to 3600 |
| `ready_at`, `asked_at`, `deadline_at` | TEXT NULL | set when the last blocker is done; all NULL while the gate waits |
| `answer` | TEXT NULL | `yes` or `no` |
| `answered_by` | TEXT NULL | `operator` or `default` |
| `answered_at` | TEXT NULL | when |

`task_loops`: 1 row for each review task of a loop (5.5c).

| field | type | used for |
|---|---|---|
| `review_task_id` | TEXT PK | the review task |
| `fix_phases` | TEXT (JSON array) | the phase ids of the `fix` list of the `Loop` field |
| `max_rounds` | INTEGER | 1 to 5 |
| `round` | INTEGER | the round of this review, from 1 |

`schema_moves`: 1 row for each `horch ledger step-back`, with `from_version`,
`to_version`, `at_us` and `live_processes`.

Older migrations hold 2 more tables:

- `worktree_modes`: `worktree_id`, `run_id`, `name`, `scratch`. A row marks a
  scratch worktree.
- `skill_steps`: 1 report of `horch ledger step`: `id`, `task_id`, `attempt`,
  `worker_id`, `persona`, `skill_id`, `step_id`, `status` (`done`, `skipped`
  or `blocked`), `note` and `recorded_at`.

## 5. How the fields are used: the flows

### 5.1 Queue and spawn (orchestrator)

1. The orchestrator runs `horch ledger add-map --dry-run <MAP.md>`. It
   checks the map and every ticket against `docs/specs/ticket-format.md`,
   names each problem as `<file>:<line>: <problem>`, and writes nothing.
   Then it runs `horch ledger add-map <MAP.md>`, or `horch ledger add` once
   per ticket: `task_file`, `primary_persona`, `fallback_persona`,
   `parallel`, `blocked_by`, `own`/`do_not_touch` files, `land_check`.
   `add-map` also stores `ticket_snapshot`, `ticket_sha`, `work_kind`,
   `review_mode`, `check_none`, `category` and a `gate:` hold from the
   `Gate` cell. It refuses a ticket that is already a
   task of the run unless `--again` is given.
   A one-off goes through `horch ledger task "<title>" --persona <p>
   [--file <ticket>] [--check "<cmd>"|none]`. It queues the task in the
   active solo run of the workspace, makes that run when it is absent, and
   prints `Run next: horch spawn <p> --run <slug>`. A new solo run takes its
   name from the title of its first task: slug `solo-<title>`, run branch
   `fleet/<title>`. A name in use gets `-2`, `-3` and so on. A title with no
   ASCII letter or digit gives `one-off-<YYYY-MM-DD>`. `run new` and
   `worktree new` refuse a name with an opaque id: 12 or more consecutive hex
   characters with at least 1 digit.
2. It runs `horch ledger plan-workers`. For each persona that prints the
   number of tasks claimable now, minus the live workers of that persona in
   `spawning`, `starting` or `claiming`. That is how many to spawn.
3. It spawns that many: `horch spawn <persona>`. A spawn takes no task text;
   task text is refused with the `horch ledger task` line to use instead.
   The task the worker gets is fixed: "Run horch ledger claim." A spawn
   with no `--run` joins only the active run of its own workspace. A run
   with no `workspace_id` (made outside herdr by an older horch) needs
   `--run <slug>`. A `--resume` spawn inside a run claims too.
   When the next task of the persona has a choice in `Runs on`
   ([ticket-format.md](ticket-format.md)), the spawn sets
   `workers.target_task_id` to it and starts with that harness, model and
   effort. A worker claims only a task with the choice that it started with.
   `ledger refresh` and `ledger fallback` refuse to change the choice or the
   teammate while a worker that started for the task is on its way.
   A resumed worker keeps what it ran with. The spawn reserves the task that
   its session worked on, which horch finds by `--replaces` or by the session.
   While that task has not ended, the worker claims no other one, and the
   spawn is refused when it cannot get it.
4. Quota: `horch quota` and a REFUSED/NOTE line from spawn are warnings.
   The orchestrator tells the operator that a pool is low, then goes on
   unless the operator says stop. If the primary truly cannot start (the
   harness is missing, spawn refuses), the orchestrator runs
   `horch ledger fallback <task> "<reason>"` and spawns the fallback.

### 5.2 Claim (worker)

1. `horch worker` writes `supervisor_pid`, `supervisor_started`, status
   `starting`, then starts the agent and writes `agent_pid`,
   `agent_started`. It starts the heartbeat thread (`last_checkin_at`).
2. As soon as the session id is known, it writes `session_id` and
   `transcript_path`.
3. The agent runs `horch ledger claim`. In 1 `BEGIN IMMEDIATE` transaction
   it picks the claimable task with the lowest `priority`, then the lowest
   `seq`, where `claimable_by = workers.persona`. It sets `tasks.status =
   running`, `current_worker_id`, `attempts + 1`, and on the worker
   `task_id`, `attempt`, `status = working`, `claimed_at`.
4. The claim prints: the ticket snapshot (with the first 12 hex
   characters of `ticket_sha`), then the `task_file` path, the `own` and
   `do_not_touch` files, the worktree to use, and for a retry the previous
   attempts: their `summary`, `transcript_path` and the worktree they left.
   The snapshot is the ticket; the file is context only, and can differ.
   When the last attempt ended `handed_off`, the claim prints
   `PRIOR WORK: read <path> first` before the snapshot. For a task with a
   phase, the claim also prints what to do with an open choice between 2
   gates ([ADR 0309](../adr/0309-the-claim-tells-a-worker-of-a-phase-not-to-wait-between-2-gates.md)).
5. **Handoff:** `horch ledger handoff <path>` (worker, path must exist).
   In 1 transaction the worker ends `incomplete` with `end_reason =
   handed_off` and `handoff_path`; the task returns to `queued` first in
   line, holding its worktree; a `startable` wake is written. In a pane it
   then reports and closes as `horch done` does. The compaction handoff
   route and the orchestrator respawn both use it.
6. **No task:** the claim sets `status = no_task` and prints the 1 line to
   send. The agent sends
   `horch tell orchestrator '[<role>] NOTE: No task for <persona>. I exit. PID <supervisor_pid>.'`
   and ends its turn. `horch worker` sees the agent exit and closes its own
   pane by its exact `pane_id`. A `stops` row with `requested_by = self`
   records it.

### 5.3 Heartbeat and the progress check

2 different signals:

- `last_checkin_at` - written by `horch worker` every 30 s. The agent cannot
  write it: an agent in a long thinking turn runs no command. So it proves
  the process lives, not that it makes progress.
- `last_progress_at` - moved by the agent's own `ledger progress` and
  `ledger note`, or by the watchdog when it sees progress for the agent.

A horch watchdog process (1 per run, single-instance by lock, like the mail
courier) checks each `working` worker every `check_every_s` and writes 1
`checks` row. It decides like this:

1. **Process gone.** `pid_alive = 0`, or `checkin_age_s > heartbeat_stale_s`
   and the supervisor PID is gone: verdict `dead`. Go to 5.4 at once - a
   process that does not exist cannot resume. Rounds are only for a
   process that lives but shows no progress.
2. **Agent progress.** `last_progress_at` moved since the last check:
   verdict `progress`, `stall_rounds = 0`.
3. **Proxy checkin.** The agent made no ledger call, but 1 of these moved:
   - `transcript_bytes` grew or `transcript_mtime` is newer;
   - `herdr_seq` changed;
   - the screen timer ran the whole interval:
     `timer_delta_s >= elapsed_s - timer_tolerance_s`
     (example: 10m then 20m, 10 min apart).
   Verdict `proxy_checkin`: the watchdog writes `last_progress_at = now`
   for the worker with the source, and `stall_rounds = 0`. A new transcript
   write or `herdr_seq` is only the answer to an idle nudge when the pane is
   `idle` and the nudge came since the last check: the verdict is then
   `no_progress` with the same `stall_rounds`.
4. **Suspect.** The timer moved less than the clock
   (example: 10m then 15m, 10 min apart: it stopped or restarted about
   5 min ago), or herdr says `idle` while the task is `running`. The
   watchdog verifies at once: PID alive, herdr status, transcript mtime.
   If the transcript was written after the timer stopped, it is
   `proxy_checkin`. If herdr shows `working`, go to step 5: a frozen timer
   under a `working` spinner has the same cap. Else verdict `no_progress`.
5. **Herdr fallback.** Nothing above moved, but herdr shows `working`
   (a harness with no timer format, a session with no transcript, or 1
   long tool call): verdict `proxy_checkin` with source `herdr_state`,
   at most `2 * runs.stall_rounds` checks in a row (6 checks, 60 min with
   the defaults). The next such check is `suspect`, and the watchdog wakes
   the orchestrator once with the pane id. The check after a `suspect`
   is `dead`, so a stuck spinner cannot hold a task forever. Go to 5.4.
   Herdr `idle` or no herdr status goes on to step 6.
6. **Nothing moved:** verdict `no_progress`, `stall_rounds + 1`. On the
   first `no_progress` the watchdog tells the orchestrator, and the
   orchestrator asks the worker for an update with `horch tell`.
7. At `stall_rounds = runs.stall_rounds` (3 checks, 30 min with the
   defaults): verdict `dead`. Directly before the reap the watchdog looks at
   the worker again. A signal of steps 2 and 3 since the check, except the
   screen timer, stops the reap. Else go to 5.4.

Before these steps, and also before `check_every_s` is over, each pass looks
for a safeguard stop: the last turn in the transcript of the worker is a stop,
nothing was written for 120 s, and herdr does not show `working`. The verdict is
then `dead` with the note `safeguard stop: the operator decides`, except while
a `horch ledger finish` of the worker runs
([ADR 0281](../adr/0281-a-safeguard-stop-is-held-for-the-operator.md)).

A worker in a waiting state (reviewer tasks, an open question, a
background command) skips steps 2 to 7 while the wait holds; step 1
still applies. Each `checks.note` names the signals the watchdog could
not read, for example "no timer format for harness pi; no transcript",
so `ledger show` explains a reap.

Each wait of a pass has a limit
([ADR 0269](../adr/0269-the-watchdog-and-the-spawns-have-time-limits.md)). The
orchestrator gets 1 `held` wake when one is reached, or as the item says:

- A pane host call ends after 10 s. The state of the pane is then unknown: the
  verdict is `no_progress` with the same `stall_rounds`, and the pane never
  counts as gone.
- A pane that shows a line of `USAGE_LIMIT_LINES` gives `no_progress` with
  `stall_rounds = 0` for 6 h after `last_progress_at`. Then step 6 applies.
- A program that the harness started in its own process group after the claim
  gives `no_progress` with `stall_rounds = 0` for 6 h after `last_progress_at`,
  in place of the verdict of step 4, 5 or 6. The wake comes at the first such
  check. It names the program, its age and the time of the reap. Then the
  verdicts of the steps apply
  ([ADR 0303](../adr/0303-a-running-background-program-keeps-a-quiet-worker-for-6-hours.md)).
- A `background` wait of 2 h is told with its reason. It still holds for 24 h.
- While the question files cannot be read, a worker whose process runs is not
  reaped. The checks go on.

The watchdog tells the orchestrator only when a verdict changes or a limit is
reached, so a healthy fleet makes no noise.

**Orchestrator heartbeat** (`taskledger::orchestrator_heartbeat`). When
work stands still, the watchdog sends the orchestrator 1 line,
`[horch] NOTE: heartbeat: ...`, with the lists that are not empty:

- `stalled`: a live worker with no claim, progress note or transcript write
  for 600 s. A worker that waits or lands is not in the list.
- `startable`: a task that can start and has no worker on its way.
- `landing`: each task in `landing`, with its age.
- `operator`: a task held after its attempt limit, a parked worktree with
  no decision, an open question. An operator hold and a workflow gate are
  not in the list: the operator already knows them.

Its rules:

- `HORCH_HEARTBEAT_SECS` sets the period in seconds. The default is 600. 0
  turns the heartbeat off. A value that is not a number of 0 or more gives
  the default.
- The first pass of a watchdog only starts the period.
- The same names in the same lists back off: they repeat after 30 min,
  then 1 h, then 2 h, then every 4 h. A change in any list sends at once
  and resets the back-off to 30 min.
- Nothing is sent while the orchestrator pane is `working`.
- The line has at most 600 characters.
- It uses the outbox with `event = held` and a subject that starts with
  `heartbeat:`. It is not durable mail: each pass deletes the rows that it
  could not deliver, and an undelivered line does not count as sent.

**Idle nudge** (`taskledger::idle_nudge`). A check that finds a worker idle
for 600 s (`IDLE_NUDGE_AFTER_S`) types 1 line into its pane, from the sender
`horch`, through the same path as `horch tell`:
`talk to the orch, let him know where you are, and see what he wants you to do next`
(`IDLE_NUDGE_TEXT`). Its rules:

- Idle means the agent process is alive and herdr shows the pane `idle`.
  The idle stretch is the run of newest `checks` rows with `pid_alive = 1`,
  `herdr_status = idle` and the same `herdr_seq`. A check that sees another
  status or a new `herdr_seq` starts a new stretch. The stretch starts at its
  oldest such check, so the nudge comes 600 s to 600 s plus 1 check interval
  after the pane went idle.
- 1 nudge per stretch. The nudge writes an `events` row (actor `watchdog`,
  kind `note`, text `Idle nudge: <text>`) at the time of the check. A later
  check of the same stretch finds that row and sends nothing, also after a
  watchdog restart.
- No nudge for the orchestrator, a worker with an open wait (a question, a
  review or a background command), a `dead` verdict, or a pane whose last 10
  screen lines show a usage-limit line from the list in `USAGE_LIMIT_LINES`.

### 5.4 Reap and replace a dead worker

`horch ledger reap <worker>` (the watchdog runs it on `dead`; the
orchestrator can run it too). In this order:

1. `ledger stop` on the worker: TERM to `agent_pid`, wait 10 s, KILL if it
   still runs with the same start time; the same for `supervisor_pid`; then
   close `pane_id` in herdr. Each step writes a `stops` row.
2. The worker row: `status = incomplete`, `end_reason`, `ended_at`.
3. The task row: `status = queued`, `current_worker_id = NULL`,
   `priority - 1000`. After the first failed attempt of a persona,
   `claimable_by` stays. After the second, horch moves the task to its
   fallback persona, or holds it (see below).
4. Its worktree row stays `open` and keeps the branch and any uncommitted
   files. It is not cleaned.
5. An `events` row `reaped` and `requeued`, and `fallback` when the task
   moved.
6. The orchestrator spawns 1 new worker of `claimable_by`. The spawn sets
   `previous_worker_id` on the new row. Its claim takes that task first and
   prints the previous `transcript_path` (a path, never the content; the
   worker reads it in chunks), `summary` and worktree, with the
   instruction: use what you can of the previous work; read the transcript
   to learn what went wrong before you continue. `worktrees.worker_id` moves
   to the new worker.

The new worker gets its own `worker_id`, PIDs, session id and transcript.
The old row is never reused.

Each requeue of a task that lost its worker (a reap, a stop, an agent that
exited) counts the failed attempts: the attempts after `attempt_floor` that
did not end with `handed_off`. When the last turn of the lost worker is a
safeguard stop, the task is held for the operator (5.7) and none of these rules
applies. Else the first rule that matches decides:

1. The task has the run's `max_attempts` failed attempts: it is held (5.7).
2. The persona in `claimable_by` has fewer than 2 of them: the same persona
   tries again.
3. The task has an unused fallback: another persona, or the same persona with
   another choice in the field `Runs on` of the ticket. It moves there, and
   the attempts before the move do not count in rule 2. `fallback_reason` and the `fallback` event, with the actor `horch`,
   name the end of each attempt.
4. Otherwise it is held.

With the default limit of 3, a task with a fallback gets 2 attempts of its
primary and 1 of its fallback. A task with no fallback gets 2 attempts.

### 5.5 The finish pipeline (worker)

A worker in worktree mode works in its own worktree, made with
`horch ledger worktree new`, on a branch from `runs.run_branch`. A ledger row
keeps its path after its worktree is gone. When such a row holds the path or
the branch of a new worktree, the new one takes the suffix `-2`, `-3` and so
on. A failed row write removes the worktree and a branch with no commits. When
the work is complete it runs `horch ledger finish`. `finish` runs the steps of
`runs.finish_steps` in order and stops at the first that does not pass.
The worker fixes the cause and runs `finish` again; passed steps are not
repeated unless a later fix changed the files they judged.

`finish` detaches in the worker's own pane (#160). When the worker has a
role whose registered pane is the pane that runs the command, a plain
`finish` starts `horch ledger finish --run-steps` in its own process
group. It records the PID and the process start time in
`<evidence>/<task>/<worker>/finish-run.json` (the run's output goes to
`finish-run.log` beside it), sets a `background` worker wait, and returns
at once with `finish runs (PID <n>); horch tells you the result. End your
turn now`. The detached run runs the same steps (the check of a Codex
worker keeps its sandbox), then sends `[horch] NOTE: The finish of T-<n>
ended. <message> Steps: <name status, ...>.` to the worker's role as
durable mail, and ends its wait and run file. A `finish` while the run is
alive prints the same line and starts nothing. When the recorded process
is gone (`procid` compares the PID and its start time) and left no
result, `finish` prints `the detached finish (PID <n>) ended without a
result; finish runs again` and starts a new run. With `--wait` or `--json`,
`finish` waits for the live run to end, and then runs the steps that are left.
A watchdog pass finds the
same dead run first when the worker waits: it sets each `running` step
whose verdict is not `waiting` to `failed`, ends the wait, tells the
worker 1 time to run `finish` again, and removes the run file. It records the
lost run 1 time, also when it cannot reach the worker. Outside the
worker's pane, and with `--wait` or `--json`, the steps run in the
foreground; without a flag, 1 line on stderr says why. A foreground run
writes the same run file with its own PID and removes it when it ends, so the
watchdog finds a dead one too. Its result goes only to its own output: a
`finish` while it is alive says so, starts nothing and names
`horch ledger finish --wait`.

A step before `land` fails with verdict `worktree gone` when the worktree
folder is gone. It never judges the main checkout for a worktree task.

1. **check** - runs the task's `land_check` in the worktree, else the run's
   `default_check`. Passes on exit 0. Evidence: the check log. A task with
   neither fails the step with verdict `no check`, unless its ticket says
   `**Check:** none` (`check_none`): then the step is `not_applicable`. A
   shared-checkout task diffs from its claim commit, so the sweeps see its
   work.
   - **comment-sweep** runs between steps 1 and 2 (see
     [comment-sweep.md](comment-sweep.md)): `finish` queues 1 review task
     for the `comment-remover` teammate, which deletes the comments on the
     lines the task changed and commits in the work folder. The author
     waits. Passes when that task ended. `not_applicable` when the change
     has no code file. Its commit moves the tree, so step 1 runs again.
     Evidence: the teammate's report.
2. **code-sweep** - the `code-sweep` skill's review, on the branch diff
   against `run_branch`. A worker may not start subagents, so the review
   runs through the ledger: `finish` picks the reviewers by the skill's
   triage rules and queues 1 reviewer task per reviewer
   (`parallel`, persona `codex-reviewer` for Claude-built work and
   `architect-reviewer` for Codex-built work, `blocked_by` nothing). In a
   herdr pane, `finish` then spawns each reviewer itself through
   `horch spawn <persona> --run <slug>` (the spawn gate decides) and sends
   the orchestrator 1 NOTE that names them; a refused spawn leaves its task
   queued. When the socket of the pane host (`HERDR_SOCKET_PATH` or
   `HC_TERMINAL_SOCKET`) refuses `finish` with a permission error, the sandbox
   of the worker closes it, and `finish` tries no spawn. The
   tasks stay queued, the 1 NOTE says so, and the watchdog of the run starts
   the reviewers. In a run with paused automatic spawning, the NOTE asks the
   orchestrator to start them. The same holds for comment-sweep. The task's `review_mode` bounds the loop: `none` runs no review,
   `light` 1 round of at most 2 reviewers, `full` at most 3 rounds of at
   most 3 reviewers. Rounds 2 and 3 review only the change since the last
   reviewed tree, with `codex-reviewer-light` and
   `architect-reviewer-light`. A tree counts as reviewed only when every
   review of its round is done and horch can read its report. If not, the
   next round starts from the tree before it. After a rebase, `finish`
   replays the last reviewed tree onto the new base, so the round diff has
   no change of another task. When the replay has a conflict, the round
   reviews the whole branch. A finding keeps its `F<n>` id in every
   round, so answers and waivers carry. Each reviewer writes its findings
   file in the form of its ticket and ends: the headings `## Critical`,
   `## Important` and `## Minor`, each with 1 finding per list line or
   `- none`. A `## Summary` at the end is allowed. A report without a
   Critical or an Important heading, or with text that is not in the form,
   fails the step as `UNREADABLE`. It never passes. `finish` merges them
   into the report with the skill's
   verdict rules. The author worker fixes every Critical and Important
   finding, or answers an Important finding with a line `F<n>: <reason>`
   in the answers file, then runs `finish` again. The reviewers of the next
   round rule on each answer under `## Answers`: `- F<n> accepted` or
   `- F<n> rejected: <why>`. Before the last round, a new wording does not
   settle a rejected answer: the author commits a fix, or the orchestrator
   waives the finding. An open Critical finding stays open in each later
   round until a reviewer writes `- F<n> fixed` under `## Answers` or the
   orchestrator waives it. After the last round, an Important finding
   with no accepted answer and no waiver becomes a QUESTION to the
   orchestrator, not another round. The author never answers a Critical finding. Only the
   orchestrator waives a Critical or an Important finding
   (`horch ledger waive T-<n> F<k> "<reason>"`); the report and the PR body
   name each waiver and its reason. Passes when the verdict is `PASS`, or
   `WARN` with every Important finding answered or waived and every
   Critical finding waived. Each reviewer task has the other reviewer
   persona as its fallback; when the usual reviewer cannot run on this
   host, the round goes to the fallback at once. A review that the
   orchestrator cancels in the current round is queued again; a new round
   cancels the open reviews of the old one as superseded.
   `finish --rereview` reviews the same tree again when a review was
   cancelled, or ended without a report that horch can read. It does so at
   most 2 times in a round. Then the orchestrator gets a QUESTION. The round
   state belongs to the task, so a replacement worker reuses it.
   Evidence: the report.
3. **complexity-sweep** - the worker runs the `complexity-sweep` skill
   itself on the changed files and refactors what it flags. Passes when
   the analysis JSON has 0 violations in functions the branch changed.
   Rust files go to `cargo clippy` with `clippy::cognitive_complexity`.
   Evidence: the analysis JSON. `not_applicable` when no changed file is in
   a language that the analyser (TypeScript, JavaScript, Python) or clippy
   (Rust) reads.
4. **recheck** - the `land_check` again, because steps 2 and 3 changed code.
   When nothing changed since the last check that passed, the check does not
   run again in `recheck`, also when a review ended the earlier `finish`, or in
   the `land` of the same `finish`
   ([ADR 0310](../adr/0310-a-finish-runs-the-check-1-time-for-each-state-of-the-code.md)):
   the folder, the commit, the command, its sandbox, variables and `PATH`, and
   each file, also an ignored one, are the same. The verdict of the step then says
   `passed on the same code at <time>`, and the evidence of `recheck` is the
   log of that run. After a failed check, for a replacement worker, for a `land`
   that starts a later `finish` and in the shared checkout, the check runs.
5. **land** - rebases on `run_branch`, runs `land_check` outside the
   landing lock, then under the lock fast-forwards `run_branch` (only when
   it did not move meanwhile; else it rebases and checks again), pushes it
   to `remote`, writes `landed_commit`. Concurrent lands queue on the
   landing lock. The step fails before the rebase while a fix that the task
   waits for is open (5.9). A check runs at most its timeout
   (`horch ledger add --check-timeout`, default 20 minutes). A red gate fails the step and
   `run_branch` stays unchanged. A red check after a successful rebase
   puts the branch and its files back at the tip from before the rebase, with
   `git update-ref` and `git read-tree -m -u`, never with `git reset`. When the
   worker made a commit or edited a tracked file during the land, the branch
   stays on its rebase, nothing is lost, and the step note says so. Only the
   commit that the check saw lands: a new commit, an uncommitted edit or an
   untracked file after the check fails the step, also in a broker pane. The
   note names at most 5 of the changed files. A file that the check makes must
   be in `.gitignore`.
   The land lock is stale only after the check timeout (at most 24 h) plus
   10 min. The holder writes that age into the lock, and a waiter uses the
   longer of its own age and the holder's. A lock with no task (triage
   apply) uses the default 20 min, so it is stale after 30 min. A land-lock
   wait that times out (1 h) fails the step and sets the worktree row from
   `landing` back to `open`, so the next `finish` lands it.
   While a land waits for the lock, every 30 s it writes
   `waiting for the land lock; <holder> holds it` to stderr and adds the
   same line to the land log. The first notice of a wait also records 1
   `progress` event for the task, so `horch ledger events` shows the holder.
   The landed note that ends the log keeps these lines.
   The check of a Codex worker (its recorded harness, or a Codex persona)
   runs inside `codex sandbox` with the `fleet_write` profile of its pane:
   it can write only the worktree and the state root, and its TMPDIR is the
   pane's (#181). This holds for check, recheck and land.
   Every git `fetch`, `ls-remote` and `push` that horch runs (land, pr,
   triage apply, the run branch push) goes through `vcs::network`: it sets
   ssh and http stall limits as `-c` config unless the operator's environment
   or git config sets them, and kills the git child after 10 min for a push
   and 3 min for the others. The step then
   fails with the command and the bound, and the next `finish` runs it again.
   Every `gh` call of the ledger goes through `taskledger::gh` and has the
   limit of 3 min. A `gh pr create` that fails or hits the limit can have
   worked, so horch reads the open pull request of the branch and uses it.
6. **pr** - makes sure the run's PR exists (creates it from `run_branch`
   into `base_branch` if `runs.pr_number` is empty) and updates its
   description. The PR title is `runs.title`, else the title of the first
   task whose pr step creates the PR; horch never changes it after that.
   Horch removes task ids and private paths from a title. The body starts
   with `## What changes`, `## Why` and `## Gotchas`, made once from the
   note of that task; `ship-run` writes them again from the full diff.
   Then it has 1 section per task between markers
   `<!-- horch:task T-<n> -->`, holding the title, the 3 parts of the
   worker's PR note, each code-sweep waiver under its gotchas, and
   "Closes #<n>" when `issue_url` is set. A new section goes after the last
   section, so it stays inside a `<details>` block that holds them. When the
   run has no `code-sweep` step and a landed task asked for a review
   (`review_mode` `light` or `full`), the section between the markers
   `<!-- horch:task reviews -->` says how many tasks got none. When the
   body is longer than 250,000 bytes, horch shortens the other task
   sections, the oldest first, to the title, the first paragraph of
   "What changes" and the "Closes #<n>" line, and then, if that is not
   enough, to the title and the "Closes #<n>" line. The
   worker gives the note with `horch ledger pr-note <file>`; horch keeps it
   in `<evidence>/<task>/pr-note.json`. The step fails when a task with its
   own commits has no note, or when the note has an empty part, a path
   under `/Users/` or `/home/`, an HTML comment, a task id or the name of a
   worker of the run. A task that only repairs an earlier task runs
   `horch ledger pr-note --no-section "<reason>"`: an event records the
   reason and the body gets no section for the task. That is refused while the run has no
   PR, and for a task with a code-sweep waiver. The task's own commits are
   those of `landed_commit` that neither `base_branch` nor an earlier land
   of the run holds. A task with no commit of its own (a gate task) needs
   no note, and the step is not applicable. The creation of the PR and the
   updates run under the PR lock of the repository, so 2 workers never
   create 2 PRs or overwrite each other's section. The PR lock has the stale
   age and the stderr notice of the land lock, and the step never waits for a
   landing. Passes when the PR's head contains `landed_commit`.
7. **cleanup** - removes the worktree only when no work can be lost. All of
   these must hold first; if one does not, the step fails and nothing is
   deleted:
   - `run_branch` on `remote` contains `landed_commit`;
   - the worktree has no modified, staged or untracked files (ignored
     files, such as build output, may go);
   - no stash entry names the branch;
   - the branch has no commit that `run_branch` does not contain.
   Then it measures `bytes_on_disk`, runs `git worktree remove <path>`
   (never `--force`) and `git update-ref -d <branch ref> <checked tip>`,
   checks that `path` is gone, and writes `cleaned`. A removal error after the
   checks writes `cleanup_failed`; each watchdog retries it at most once an
   hour, and the event is written again only when the reason changes.
   Cleanup only ever deletes a `path` that is in the `worktrees` table. It
   never globs `.worktrees/*`.

`horch ledger done "<summary>"` refuses until every step of the attempt is
`passed` or `not_applicable`. The only way past a step is
`--unlanded "<reason>"`, which keeps the branch and worktree, sets
`unlanded`, and tells the orchestrator. The task is parked (held with
`held_reason = unlanded`) with its worktree: its dependents stay blocked
on it, and `horch ledger requeue` resumes it on the same worktree.
`done` also refuses while the worktree has commits after the land that are not
on the run branch, and the next `finish` lands them. A member of a shared
worktree may close before its group lands, because the group land checks and
lands every commit of the branch; after the group landed, `done` refuses the
late commits of that member too.

A worker in shared mode (no worktree) runs the same steps; `land` is a
pathspec commit plus push, and `cleanup` is `not_applicable`.

### 5.5a Ideas become queued tasks

1. The operator and the orchestrator discuss an idea until it is vetted. The
   orchestrator runs the `grill` skill. When the need is not clear yet, it
   first writes the product requirements to `ai_docs/plans/<slug>/prd.md`.
   Then it asks 1 decision at a time and writes the settled decisions to
   `ai_docs/plans/<slug>/brief.md`.
2. The orchestrator writes the brief and queues a spec-writer task, then a
   ticket-writer task, through the ledger like any other work.
3. The spec is `ai_docs/plans/<slug>/spec.md`; the tickets and `MAP.md`
   are in `ai_docs/plans/<slug>/tickets/`. Each ticket starts with the field block of
   `docs/specs/ticket-format.md`. `MAP.md` lists each ticket with its
   blockers. `horch ledger add-map --dry-run <MAP.md>` checks them, then
   `horch ledger add-map <MAP.md>` queues every ticket of it in 1
   transaction, with `spec_ref` and `issue_url` set. A run stays `active`
   while the operator keeps adding ideas.
4. `add-map` (also with `--dry-run`) prints 1 line per ticket:
   `<key> [<category>] persona: <p> | shortlist: <top 3 specialists with
   scores> | generic: <generic teammate>`. The category is the ticket's
   `**Category:**`, else the majority category of its `**Skills:**`, else
   `general` with a `WARN:` and a hint. A persona outside the category gets
   `(outside category <c>)` and a notice line.
5. A multi-phase journey comes from a workflow in `workflows/` ([ADR 0227](../adr/0227-workflows-live-as-yaml-and-guides-in-workflows.md)).
   `horch workflow list` lists them. `horch workflow plan <id>` prints the
   questions and the phases; with `--out <dir>` it writes `MAP.md` and 1
   ticket per phase, which `add-map` queues as usual. `--out`
   needs `--request <text>` or `--request @<file>`: the plan
   folder gets the text as `request.md`, and each ticket names that file with
   its absolute path. Another request in the same folder gets
   `request-<n>.md`, and no request file is replaced. `--scope`, `--check`,
   `--include`, `--skip`, `--dry-run` and `--force` shape the plan.
   `--next` prints which phases of the active run are completed, active,
   gate-waiting, queued or unqueued.
6. A `Gate` column in `MAP.md` makes a workflow gate (5.7). A cell with a
   question, with or without an `operator:` prefix, queues that ticket held
   at the gate. An empty cell or `none` queues it open. A cell can also give a
   default answer and a time (5.5c).

### 5.5b The review gate and its notes file

The operator reviews each spec and each `MAP.md` before the next step of
5.5a starts. The orchestrator asks for the review. The result goes in a
notes file:

- Path: `ai_docs/plans/<slug>/review-<target>-<n>.md`. `<target>` is
  `spec` or `map`. `<n>` is the review round, from 1.
- Header: `Reviewed: <path>` and `Blob: <git blob sha of that file>`.
- Then 1 line `Result: approved|annotated|dismissed`.
- Then, in a file the review page wrote, 1 line `Next: <instruction>`. It
  comes from the operator's verdict:

  | verdict | `Result:` | `Next:` |
  |---|---|---|
  | approve, no notes | `approved` | `Apply the notes and the directions, then start the next step. No second review is needed.` |
  | approve, with notes | `annotated` | the same as above |
  | revise | `annotated` | `Apply the notes and the directions, then show the revised <target> to the operator again.` |
  | stop | `dismissed` | `Do not start the next step. Ask the operator.` |

- Then the notes, numbered `N1`, `N2`, and so on, ordered by line range.
  Each note has a kind (`change`, `question` or `delete`), a line range of
  the reviewed file, the start of the first line in quotes (at most 80
  characters), and the operator's text. A note made on a walkthrough step
  starts its text with the step id in brackets: `(<step>) <text>`.
- Then, when the operator answered decisions or lists of the walkthrough,
  a section `## Directions`: 1 line `- <title>: <answer>` each. An answer
  the operator left at the recommended option ends with
  `(not picked; recommendation)`.
- Then, when the operator marked steps as read, a section
  `## Steps marked as read`: 1 line `- <step id>` each.

`approved` lets the next step start. `annotated` with the approve `Next:`
line lets the next step start after the orchestrator applies the notes and
the directions. `annotated` with the revise `Next:` line, or with no `Next:`
line, makes the orchestrator queue a revision task for the same writer,
with the notes file path in the brief, and show the revised file again.
`dismissed` is not an approval: the orchestrator asks again or stops.
The orchestrator records each result in `decisions.md`. When the operator
answers in chat, the orchestrator writes the notes file in the operator's
words, with no `Next:` line. The writer answers each note under a
"Revision <n>" section of its output: "applied", or
"not applied: <reason>".

`horch review <FILE> [--slug <SLUG>] [--target <spec|map>] [--no-open]
[--port <PORT>]` writes this file. It serves a review page on
`127.0.0.1` ([ADR 0229](../adr/0229-horch-review-serves-a-local-review-page.md)). The operator walks the steps of the file, adds notes
to line ranges, answers the decisions, and submits a verdict. The page
then writes the notes file and sends the orchestrator 1 mail line from
`operator` with the result and the path of the notes file. A question the
operator asks on the page reaches the orchestrator as mail, and
`horch review answer <id> "<text>"` puts the answer on the page.

Example, `ai_docs/plans/retry-limit/review-spec-1.md`:

```markdown
# Review: spec, round 1

Reviewed: ai_docs/plans/retry-limit/spec.md
Blob: 3f2a9c41d07e5b8a1c6e2f90d4b7a3c5e8f1d2a6
Result: annotated

N1 change L12-L14 "As an operator, I want the retry limit in the con"
Read the limit from the config file only. Drop the environment variable.

N2 question L40-L40 "A negative limit means retry forever."
Is "retry forever" needed? I expect a refusal instead.

N3 delete L58-L63 "## Further Notes"
Remove this section. It repeats the Solution.
```

Example from the review page, `ai_docs/plans/retry-limit/review-map-2.md`:

```markdown
# Review: map, round 2

Reviewed: ai_docs/plans/retry-limit/tickets/MAP.md
Blob: 9b1e04c7a2d35f68e0b4c19a7d2e5f3a6c8b0d14
Result: annotated
Next: Apply the notes and the directions, then show the revised map to the operator again.

N1 change L8-L8 "| 02 | [Apply the retry limit to every request](02-retry-limit-requests.md) | 01"
(waves) Run 02 beside 01. It reads the limit from the default until 01 lands.

## Directions

- Where does the limit live?: Config file
- Backoff: Exponential (not picked; recommendation)

## Steps marked as read

- overview
- waves
```

### 5.5c Gates with a default, fan-out and review loops

A workflow plan (5.5a) uses these 3 forms. Each one also works in a map that
a person writes. The fields are in
[ticket-format.md](ticket-format.md).

**A gate with a default answer**
([ADR 0285](../adr/0285-operator-gate-with-default-answer-and-timeout.md)).
The `Gate` cell reads
`operator (default yes after 30s): <question>`. `add-map` writes the hold of
5.7 and 1 row of `task_gates`. No other task can wait for such a ticket.

- The time starts when the last blocker is done. The watchdog applies the
  default at the deadline and sends the orchestrator 1 `NOTE`. When a blocker
  opens again, the gate waits again and its times are deleted.
- `horch ledger gate ask T-<n>` prints the question and restarts the time
  1 time, only before the deadline.
- `horch ledger gate answer T-<n> yes|no` records the answer of the operator.
  It wins over the default, before and after the deadline. `yes` queues the
  task. `no` cancels it and stops its worker. The command exits 1 and changes
  nothing when the work is landing or done (`no`), when the run is closed
  (`yes`), or when a blocker is still open.
- `requeue` also says yes, and `cancel` also says no.
- Both commands are for the orchestrator. A worker pane cannot run them.

**Fan-out**
([ADR 0286](../adr/0286-fan-out-phases-expand-with-add-map-into.md)). A ticket
with `Fan-out` is a placeholder that no worker claims. It waits at its gate,
and `requeue` refuses it. With no gate it is a step of the orchestrator: horch
spawns no worker for it, and `status` names the command that expands it.

```bash
horch ledger add-map <MAP.md> --into T-<n> --dry-run
horch ledger add-map <MAP.md> --into T-<n> --answer "<words of the operator>"
```

1 transaction queues the tickets of the map, makes each open task that waits
for T-n also wait for every new ticket, and ends T-n as `done` with the summary
`expanded into T-a to T-b`. It queues nothing when a blocker of T-n is not
done, when a primary or a fallback is not in `Team` or a `Member` line, when
the map has too many or too few of a `Member` kind, when a ticket has
`Check: none`, or when T-n waits at a gate and there is no `--answer`. Each new
ticket gets the phase of T-n, at least its `Review` mode, and its `Reviewers`.
horch reads the map from the tip of the run branch, and from the project
folder when the branch does not have it.

**Steps of the orchestrator**
([ADR 0302](../adr/0302-a-ticket-says-that-the-orchestrator-or-a-team-does-it.md)).
A ticket with `Orchestrator` is a task that the orchestrator does itself. It
has no hold: `orchestrator_steps::next_action` reads it from the stored ticket,
and the board, the claim, the spawns, `status`, the heartbeat and the run state
ask that 1 function. So a restart, a compaction or a requeue cannot give it to
a worker.

- When its blockers are done, horch wakes the orchestrator 1 time with the
  paths of their reports. The heartbeat then names the step every 30 minutes,
  the text after a restart names it, and a dead watchdog starts again at the
  next command.
- `horch ledger orchestrator-step show T-<n>` prints the prompt, the paths of
  the reports, the members of a team that gave no result, and the next command.
- `horch ledger orchestrator-step done T-<n> --result <file>` ends a `decide`
  step. It copies the file to the evidence folder, and the claim of each next
  task names the copy. The same file again changes nothing. Another file is
  refused.
- `horch ledger add-map <MAP.md> --into T-<n>` ends a `plan` step.

**Teams.** A ticket with `Member` lines is a placeholder too.

- Each ticket of the team gets `**In team:** `T-<n>``, and the harness, the
  model, the effort and the skills of its `Member` line. A choice in the
  `Member` line wins over the one in the map. `refresh` keeps them.
- With no `Fan-out`, horch makes the tickets itself when the blockers are done,
  in 1 transaction. A gate of the team opens first, and each member shows its
  answer.
- `horch ledger show T-<n>` prints the goal, the state and the present role of
  each member, and the notes of all members. The claim of a member of a
  `together` team prints the same. Members write with `horch ledger note` and
  `horch tell <role>`. They do not always run at the same time: the limits of
  workers, load and pace stay in force.
- A task that is added later with `--blocked-by T-<n>` waits for each member too.
- With `at least <n>`, the team goes on when n members are done and each
  other member is cancelled, is held after failed attempts, or waits for such a
  member. horch cancels those members, and the claim of each next task names
  them. A member that works, or that the operator or a safeguard holds, is
  never cancelled: the team waits for it.
- A member that is ready and only waits for its shared worktree counts as done.
  When no open task is left in the group, horch wakes the orchestrator with
  `horch ledger group land <group>`, and the heartbeat repeats it. The group
  lands without the cancelled members, and then the next tasks start.
- A group does not land while its worktree holds a commit or an uncommitted file
  of a cancelled member or of an unknown author. The refusal and the wake name
  the task, the commits and the files. A member reverts the commits, or the
  orchestrator lands them with `--with-cancelled <T-n or commit> --reason
  "<why>"`, which the ledger keeps. horch deletes and reverts nothing.
- The fix task of a review loop goes to a member and never to the orchestrator,
  also when horch made the tickets of the team.
- 1 wrong team stops no other team: each team changes in its own transaction.

**Review loops**
([ADR 0287](../adr/0287-artifact-review-loops-advance-in-completion-transaction.md)).
A ticket with `Loop` is a review whose report ends with `Verdict: accept` or
`Verdict: changes`. `ledger done` refuses a report with no verdict, with
`not-run`, or with a verdict that disagrees with its open findings (lines that
start with `- [ ]`). On `changes`, the transaction that marks the review done
queues a fix task and a new review, and each task that waited for the review
also waits for the new one. The fix task owns the `Own` paths of its fix phases
and each file that their tasks changed. The loop stops at `max` rounds, or when a round has
no fewer open findings than the round before it. The waiting tasks then go on
the hold `gate: Phase <id> still asks for changes after <n> rounds.
Continue?`, which has no default. When no waiting task can take the question,
the fix task gets it, and the claim of the next review also shows the answer.

### 5.6 Done and "is the run done?"

- `ledger done` writes `tasks.summary`, `status = done`, `finished_at`;
  `workers.summary`, `status = done`; an `events` row; then tells the
  orchestrator `[<role>] DONE: ...` as today. A `ledger done` that stopped
  after the ledger write and before this report sends it when it runs again.
- `horch done` then starts a detached, hidden `horch close-pane <pane>`,
  prints that the pane closes in 2 s, and exits 0. The child waits until
  the `horch done` process ends (end of file on its stdin), waits 2 s, and
  closes the exact pane. If the child cannot start, `horch done` closes the
  pane at once. A late close that fails writes a `stops` row with
  `requested_by = self` and `result = error`.
- `horch ledger status` prints each task with its state, worker and age,
  and exits 0 only when the run is settled: every task is `done` or
  `cancelled`, no task is parked, and every worktree is `cleaned`,
  `archived`, `trashed` or `scratch`. It lists every unsettled item. The
  `settled` wake and `run close` use the same function. The orchestrator
  uses that, not its memory, to decide the run is finished.
- `horch ledger run gate [--check <cmd>]` runs the run check on the
  run-branch tip in `.worktrees/_gate-<slug>` and writes a `run_gates` row.
  `horch ledger run close` refuses until the run is settled, a passing gate
  exists for the current tip, and the run PR is merged (or
  `--pr-declined "<reason>"` is given). It names the missing item.
  `--abandon "<reason>"` cancels every open task and stops its worker.
- A local-only run (`runs.remote` is NULL) never pushes and opens no PR.
  `run close` needs no PR for it and prints
  `NOTE: run <slug> is local only and pushed nothing. Its result is the
  local branch <run branch> at <tip>.` `horch ledger status` prints
  `Remote: none (local only).` for it. `horch worktree triage` withholds
  and refuses its PR action. `run new` records the commit that the run
  branch points at in the run's `run_created` event. A run whose run branch
  still points at that commit closes with no gate. A run with no recorded
  commit needs the gate.

### 5.7 Holds, gates and repairs

A held task stays `queued` and gets a `held_reason`. No new status is
added ([ADR 0221](../adr/0221-operator-holds-and-workflow-gates-use-held-reason-prefixes.md)). The prefix of `held_reason` names the kind of hold:

| `held_reason` | set by | the task |
|---|---|---|
| `unlanded` | `ledger done --unlanded` | is parked with its worktree (5.5) |
| `<n> attempts failed` | a requeue at the run's `max_attempts` (`run new --max-attempts`, default 3), or after 2 failed attempts of a persona when no fallback is left (5.4). A handoff is not a failed attempt | is attempt-held; the orchestrator gets a `held` question |
| `operator: <reason>` | `ledger hold <task> "<reason>"` | is held by the operator |
| `operator: safeguard stop: the operator decides` | a requeue after a safeguard of the model stopped the worker (5.4) | is held by the operator; the orchestrator gets 1 `held` question |
| `gate: <question>` | `add-map`, from the `Gate` cell of the map row | waits at a workflow gate |

- A held task is not claimable. It stays out of `plan-workers`, the
  `startable` wake and the heartbeat's `startable` list. It keeps the run
  unsettled.
- `ledger hold` takes a queued or running task that is not held. A running
  task's worker is stopped by its recorded PIDs and pane, as `ledger stop`
  does. This hold sends no `held` question.
- A gate hold stays silent while a blocker of the task is open. When its
  last blocker is `done`, horch sends the orchestrator 1 question:
  `[horch] QUESTION: T-<n> waits at an operator gate: <question>. Its
  blockers are done. Ask the operator, then open the gate with horch ledger
  requeue T-<n> "<reason>".` A fan-out ticket names `add-map --into` in place
  of `requeue`, and a gate with a default names `gate ask` and `gate answer`
  (5.5c).
- `ledger status` names the hold and its release: `held by the operator:
  <reason>` or `waits at an operator gate: <question>`, each with the
  `requeue` command.
- `ledger requeue <task> "<reason>"` releases every kind of hold. It sets
  `attempt_floor` to the attempt count, so the task gets the run's attempt
  limit anew, and resumes a parked task on its worktree.
- A task held for failed attempts needs a change before `ledger requeue`
  takes it: another ticket text (`ledger refresh`) or another persona
  (`ledger fallback`) than the last attempt had. A refresh that ends at the
  same sha256 is no change. The refusal names each choice with its command.
  `ledger requeue <task> --same "<why>"` repeats the task with no change and
  records why. A parked task, an operator hold, a gate hold and a cancelled
  task need no change.
- `ledger set-check <task> "<cmd>"|none --reason "<why>" [--timeout <s>]`
  replaces the check of an open task. It resets the `check` and `recheck`
  steps, so they run again, and writes an orchestrator note with the old
  and the new check. A done or cancelled task needs a requeue first.
- `ledger refresh <task>` reads the edited ticket file of a queued or held
  task again. It checks the ticket format first and changes nothing on a
  problem. Then it stores the new title, personas, parallel flag, check,
  kind, review mode, skills, owned and do-not-touch files, snapshot and
  sha256, and writes an orchestrator note with the old and the new sha256.
  A running or landing task refuses: its worker reads the old ticket.

### 5.8 Facts, automatic spawning, auto-merge and no-commit tasks

**Facts.** `horch ledger facts [--run <slug>] [--scope run|project]
[--as-of <RFC 3339>] [--project-runs <n>] [--json] [--task T-<n>] [--work]
[--records]` prints the run board of 1 run. It reads and writes nothing. `--json` prints
the same bytes as `GET /api/runs/<slug>/board`, and `--task` with `--json`
prints the deep dive of 1 task ([ADR 0265](../adr/0265-missing-run-board-signals-pass-through-one-fact-adapter-shared-by-cli-and-http.md)).
A signal that the ledger did not record prints `not recorded`.

`horch ledger facts --records [--json]` prints the recorded facts of the run
instead of the board: run states, wait spans, messages, questions,
conflicts, changed files, compactions, searches, run files, automatic spawns
and merge checks. The projection is `horch_core::taskledger::facts`. A signal
family with no rows prints `not recorded` in text and `"recorded": false` in
JSON. `horch ledger facts --json` without `--records` stays byte-equal to
`GET /api/runs/<slug>/board`.

**Automatic spawning.** The watchdog runs `plan-workers` on every pass and
spawns a worker for each startable task, under 5 guards
([ADR 0233](../adr/0233-horch-spawns-workers-for-startable-tasks-under-capacity-limits.md)):
the foreign ledger, the pause flag, `auto_spawn_max_workers` (default: half
the CPUs, and at least 2), `auto_spawn_max_load_factor` (default `1.0`) and
`auto_spawn_max_pace` (default `1.5`), the last 3 from `policy.json`. The load
guard adds 4 to the 1-minute load average for each live worker of any run
that horch spawned less than 120 s before the pass started, or during the
pass. A ledger is foreign when
`HORCH_LEDGER_DB` moves it and the state folder is still the default one. A
refused spawn is a `spawn_refused` wait with the `sub_reason`
`foreign_ledger`, `auto_spawn_paused`, `worker_limit`, `load_limit`, `pool_pace`, `usage_limit`
or `harness_unavailable`. A task with a `held_reason` is never spawned for.
While the run is not paused, the watchdog sends the orchestrator no
`startable` wake. It sends 1 `held` wake for a task when a spawn needs a
decision, and 1 each day while automatic spawning cannot run, for example
because `policy.json` is damaged. A `horch spawn` that does not end within
10 min is ended and counts as a failed launch. An agent that ends before it
claims its task counts as a failed launch too.

- `horch ledger auto-spawn status [--run <slug>] [--json]` reads the flag.
- `horch ledger auto-spawn pause [--run <slug>] [--reason "<why>"]` and
  `horch ledger auto-spawn resume [--run <slug>]` set `runs.auto_spawn_paused`.
  They change no task and stop no worker.

**Auto-merge.** It is off by default. `horch fleet --auto-merge` (env
`HORCH_AUTO_MERGE`) turns it on for the runs of that fleet that have a
remote, and `--merge-method squash|merge|rebase` (env `HORCH_MERGE_METHOD`)
picks the method. `horch ledger run merge [--run <slug>] [--dry-run] [--json]`
checks 6 conditions (`run_gate_green`, `ci_green`, `pr_mergeable`,
`no_open_question`, `no_held_task`, `no_unanswered_important_finding`),
records each attempt in `run_merges`, and calls `gh pr merge` only when all 6
hold. It refuses a local-only run and a run with `auto_merge` 0
([ADR 0234](../adr/0234-a-run-has-1-pull-request-and-horch-merges-it-only-when-the-operator-opted-in.md)).
A merge to `main` with a `CHANGELOG.md` line publishes a release.

**No-commit tasks.** A report task, and a solo `horch ledger task --file
<brief> --check none` task, finish as `done` with every code finish step
`not_applicable` when they make no commit. `horch ledger done "<summary>"
--output <path>` records a file written outside a worktree. Before `cleanup`
removes a zero-commit worktree, horch copies the ignored files under
`ai_docs/` into the evidence folder ([ADR 0235](../adr/0235-no-commit-tasks-with-check-none-finish-as-done-with-recorded-outputs.md)).

### 5.9 A worker hands an error to a debugger

`horch ledger debug "<title>" --evidence <file> [--own <path>]...
[--blocks-me]` queues 1 task for the persona `debugger` in the run of the
worker, prints its id and returns
([ADR 0279](../adr/0279-a-worker-hands-an-error-to-a-debugger-through-the-ledger.md)).
Automatic spawning (5.8) starts the debugger. The rules are in
`taskledger::debug`.

- The task is `work` with `parent_task_id` = the task of the reporter. Its
  check is the default check of the run, with a limit of 24 hours. Its ticket
  names the check, the limit and the copy of the evidence in the evidence
  folder. `--own` paths follow the `Own` rules of every task.
- horch refuses the command from a pane with no running task, from a
  `debugger`, from a worker whose task is an error report, from a teammate with
  `spawn_only`, and in a run with no default check.
- A task has at most 3 open error reports. A second report with the same title
  and the same evidence prints the id of the first one.
- `--blocks-me` adds a `task_deps` row: the task of the reporter lands after the
  fix ends (`done` or `cancelled`). `land` then fails with the verdict
  `waits for a fix`, and the worker waits (`worker_waits`, kind `reviewers`).
  horch refuses the flag when the fix would wait for the reporter, and for a
  review task.
- The orchestrator gets 1 `NOTE` when the task is queued (outbox event
  `startable`, subject `debug:<task_id>`).
- When the fix is done, the live worker of the reporter and each live worker
  whose landing it blocked get 1 `NOTE` with the commit. When the fix is
  cancelled, the same workers get 1 `NOTE` that no fix comes, and the
  orchestrator gets no `NOTE` that they wait: their landing is free. A fix that
  is parked unlanded sends none.

## 6. The CLI

All under `horch ledger`. `--json` on every read command.

| command | who | does |
|---|---|---|
| `add --file <ticket> --primary <p> [--fallback <p>] [--parallel\|--exclusive] [--blocked-by T-n ...] [--own <path> ...] [--no-touch <path> ...] [--check "<cmd>"] [--phase <ph>]` | orchestrator | queue 1 task |
| `plan-workers` | orchestrator | per persona: how many workers to spawn now |
| `fallback <task> "<reason>"` | orchestrator | let the fallback persona claim it |
| `task "<title>" --persona <p> [--file <ticket>] [--check "<cmd>"\|none]` | orchestrator | queue 1 one-off task in the workspace's solo run `solo-<title>` (added by trace-fixes) |
| `cancel <task> "<reason>"` | orchestrator | drop a queued or running task, and stop its worker by its recorded PIDs. Then remove its worktree when that is proved empty, else print why it stays (4.9) |
| `status [--run <id>]` | anyone | the board; exit 0 only when the run is settled (5.6). Its `Orchestrator` lines show the respawns, a recorded stop, and an orchestrator that is gone or in another workspace, with the claim command. It names the done tasks that asked for a code review and got none, because the run has no `code-sweep` step, and `facts` does too. |
| `show <task\|worker>` | anyone | 1 row with its events, checks, stops |
| `claim` | worker | take the next matching task, or record `no_task` |
| `progress "<text>"` | worker | a milestone; moves `last_progress_at` |
| `note "<text>"` | worker | same as today's `horch note` |
| `debug "<title>" --evidence <file> [--own <path> ...] [--blocks-me]` | worker | hand an error outside its task to a `debugger` and continue (5.9) |
| `worktree new <name> [--from <ref>]` | worker | create the worktree and its row, branched from the run branch or `<ref>` (`--from` added after v0.3.0) |
| `worktree scratch <name>` | worker | a recorded throwaway worktree that never lands (added after v0.3.0) |
| `worktree drop <name> --reason "<why>" [--keep-branch]` | worker, orchestrator | drop a clean worktree that will not land (added after v0.3.0). It refuses the worktree of a cancelled task and names `horch worktree triage apply` |
| `finish` | worker | run the finish pipeline from the first step not passed (5.5) |
| `pr-note <file>`, `pr-note --no-section "<reason>"` | worker | give the text of the task's PR section, or the reason that it has none (5.5) |
| `steps [<task>]` | anyone | the finish steps of a task with their evidence |
| `add-map <MAP.md> [--dry-run] [--again]` | orchestrator | queue every ticket of a ticket map (5.5a); `--dry-run` checks and writes nothing. Like `add` and `task`, it warns when a ticket asks for a review and the run has no `code-sweep` step |
| `add-map <MAP.md> --into T-<n> [--answer "<text>"] [--dry-run]` | orchestrator | queue the tickets of the map in place of a fan-out ticket, and end it (5.5c). `--into` excludes `--again` |
| `gate ask <task>` | orchestrator | print the question of a gate with a default, and restart its time 1 time (5.5c) |
| `gate answer <task> yes\|no` | orchestrator | record the answer of the operator (5.5c) |
| `orchestrator-step show <task>` | all | print the prompt, the reports and the next command of a step of the orchestrator (5.5c) |
| `orchestrator-step done <task> --result <file>` | orchestrator | end a `decide` step with its result (5.5c) |
| `run new <slug> [--title "<text>"] [--check "<cmd>"] [--remote <name>\|--no-push] [--max-attempts <n>]` | orchestrator | create the run and its run branch from the main branch; `--title` sets the PR title, `--check` sets `default_check`, `--remote` names a configured remote, `--no-push` makes a local-only run (5.6). The line `Reviews:` of its output names the review steps of the run |
| `run gate [--check "<cmd>"]` | orchestrator | run the whole-run check on the run-branch tip (added by trace-fixes) |
| `run close [--pr-declined "<reason>"\|--abandon "<reason>"]`, `run list` | orchestrator | close a settled, gated run with a merged or declined PR; list the project's runs (added after v0.3.0) |
| `run merge [--run <slug>] [--dry-run] [--json]` | orchestrator | check the 6 merge conditions and merge the run PR when auto-merge is on (5.8) |
| `auto-spawn pause [--run <slug>] [--reason "<why>"]`, `auto-spawn resume [--run <slug>]`, `auto-spawn status [--run <slug>] [--json]` | orchestrator | stop, restart or read automatic worker spawning for 1 run (5.8) |
| `facts [--run <slug>] [--scope run\|project] [--as-of <time>] [--project-runs <n>] [--json] [--task T-<n>] [--work] [--records]` | anyone | the run board of 1 run; `--json` is the body of `GET /api/runs/<slug>/board`; `--records` prints the recorded run facts instead (5.8) |
| `run claim <slug> [--operator-says-gone]` | orchestrator | take a run whose orchestrator is gone (4.2); the flag is for a run that horch cannot judge, after the operator says that its orchestrator is gone |
| `run notices [<slug>] [--since <time>]` | anyone | every notice that the run wrote for its orchestrator, oldest first |
| `unblock <task> --from <task>` | orchestrator | drop 1 dependency (added after v0.3.0) |
| `requeue <task> "<reason>"\|--same "<why>"` | orchestrator | queue a held or cancelled task again; releases every kind of hold. A task held for failed attempts needs a change or `--same` (5.7) |
| `hold <task> "<reason>"` | orchestrator | hold a queued or running task for the operator (5.7) |
| `set-check <task> "<cmd>"\|none --reason "<why>" [--timeout <s>]` | orchestrator | replace the check of an open task (5.7) |
| `refresh <task>` | orchestrator | read the edited ticket of a queued or held task again (5.7) |
| `waive <task> <finding> "<reason>"` | orchestrator | rule that 1 code-sweep finding does not block (added after v0.3.0) |
| `events` | anyone | the run's history, oldest first |
| `path` | anyone | print the ledger file path |
| `worker` | tests, debugging | worker rows (plumbing) |
| `legacy` | anyone | the old session-ledger plumbing (see `GLOSSARY.md`) |
| `done "<summary>" [--unlanded "<reason>"] [--output <path> ...]` | worker | finish the task; `--output` records a deliverable file (5.8) |
| `handoff <path>` | worker | hand the running task to a fresh worker (5.2 step 5) |
| `checkin` | `horch worker` (internal) | write `last_checkin_at = now` |
| `watch` | the watchdog (internal) | the check loop of 5.3 |
| `import [--dry-run]` | operator, once | section 11 |
| `step-back` | operator | set the ledger from schema 17 to 15 for horch v0.8.1 and keep every record. The command saves standalone orchestrator claim links for the next upgrade and refuses while a process of the new horch runs ([order](../ledger-schema-change.md)) |
| `unfinished [--json]` | orchestrator | open findings: work that never landed |
| `reopen <finding> --file <ticket> --primary <p>` | orchestrator | queue a task for a finding |
| `dismiss <finding> "<reason>" [--cleanup]` | orchestrator | close a finding |
| `reap <worker>` | watchdog, orchestrator | 5.4 |
| `stop <worker>... ["<reason>"\|--reason "<reason>"]` | orchestrator | stop 1 or more workers, by worker id or role, by their recorded PIDs and panes |

`horch spawn`, `horch tell` and `horch inbox` stay. The claim is the only
assignment. `horch fleet stop` records a deliberate orchestrator stop.

## 7. Deterministic stop

- `horch ledger stop` is the only code that sends a signal to a worker or
  closes a worker pane.
- It takes a `worker_id`. It never takes a PID, a name, a pattern or text
  from a transcript. It reads the PID and start time from the `workers` row.
- Each signal goes to 1 PID through `procid::signal_same(pid, started, sig)`.
  On Linux it opens a pidfd, then checks the start time, so a reused PID is
  never hit. A mismatch sends nothing and records `not_same_process`.
- The pane close uses the exact `pane_id` from the row. Closing the pane
  ends any processes the agent started under it.
- A worker on another `host` is refused.
- Briefings forbid `pkill`, `killall`, `kill` with a pattern, and
  `taskkill /IM`. A unit test fails the build if horch's source or a
  briefing contains them.

## 8. What must be built (beyond the tables)

1. The SQLite store (`rusqlite`, bundled), migrations, WAL setup.
2. `horch ledger` commands of section 6.
3. `horch worker`: record both PIDs, the heartbeat thread, the session id
   and transcript path as soon as known.
4. The watchdog process and the progress rules of 5.3.
5. A screen-timer reader per harness (Codex, Claude). No code reads these
   timers today and their text changes between releases, so it is the
   last signal, after transcript growth and `herdr_seq`.
6. Windows process identity: `procid` has no start time on Windows. Use
   the process creation time (`GetProcessTimes`) and `TerminateProcess` on
   a handle opened once, so Windows stops are as exact as Linux.
7. Ledger-driven land and verified cleanup (5.5), retry of
   `cleanup_failed`.
8. The briefings: `fleet-orchestrator.md`, `fleet-worker.md` and the
   `orchestrate` skill move from "assign and tell" to "add, spawn, claim".
9. The ban test of section 7.
10. The import of section 11 and `ledger unfinished`.
11. The wake events of section 9, through the existing channel relay.

## 9. The orchestrator's place

- The operator watches the orchestrator. Nothing watches it for progress:
  it has a `workers` row (`kind = orchestrator`) with PIDs, so it can be
  stopped exactly, but the watchdog never runs stall checks on it.
- Once the work is queued and the workers are spawned, the orchestrator
  ends its turn and waits. It wakes on 1 of these, sent by horch:
  - a `[<role>] QUESTION:` or `BLOCKED:` from a worker;
  - a watchdog verdict change (`no_progress`, `dead`, a reap);
  - newly claimable tasks (a blocker went `done`), only when automatic
    spawning cannot start them: horch spawns the workers itself (5.8);
  - reviews that are in, a held task, a cancelled blocker;
  - the run turning settled, so it runs the gate, and closes the run after
    the operator merges the PR.
- Every wake is an `outbox` row (4.13). The watchdog drains it every 30 s.
  A row of a run whose orchestrator is gone, or that has no workspace, is not
  sent. It stays in the outbox with 1 event that says so, until an
  orchestrator claims the run. When horch cannot judge the orchestrator, the
  row is mailed and pushed 1 time and waits until the mail is acknowledged.
- When the orchestrator's agent PID is gone in an active run, the
  watchdog respawns it through `horch fleet`: at most 1 respawn in 10 min
  and 3 in a run, 1 orchestrator per workspace (a lock), never after a
  deliberate stop. The old row ends `handed_off` with
  `ai_docs/handoffs/orchestrator-whats-next.md`. The new orchestrator's
  first instruction names that file, `ai_docs/plans/<run>/decisions.md` and
  `horch ledger status`, in that order. A full context or an idle pane
  never causes a respawn.
- It never polls the ledger and never sleeps. It answers questions for
  itself or for workers by asking the operator.

## 10. Nobody works silently

The aim of sections 5.3 and 5.4: no worker can stop and stay "working" in
the ledger for days while the orchestrator gives it room.

- A worker whose process is gone is reaped at the next check. It does not
  wait 3 rounds: a process that does not exist cannot resume.
- A live worker with no progress is dead after `stall_rounds` checks:
  30 min with the defaults, never longer.
- Processes an agent started (tool commands, MCP servers) are not tracked
  one by one. When the agent is dead they are dead too, and the exact pane
  close ends them.
- The watchdog itself writes a heartbeat (`watchdog_checkin_at` on the
  `runs` row). Every `horch` command except a ledger read (`status`, `show`,
  `facts`, `path` and the like) checks it. If it is older than 2 x
  `check_every_s` while a task is `running`, the command restarts the
  watchdog and prints a warning, so a dead watchdog cannot hide dead
  workers. The command starts no watchdog for a foreign ledger (5.8)
  ([ADR 0236](../adr/0236-a-ledger-copy-starts-no-watchdog-and-spawns-no-worker.md)).
- `ledger status` marks any `working` worker whose last `checks` row is
  older than 2 x `check_every_s` as `UNWATCHED`.

## 11. Importing the old ledgers

The JSON session ledgers and worktree registries are imported once, in 2
stages. Old records have missing and odd fields, so the import is loose
and strict typing applies only after it.

### 11.1 Stage 1: raw copy

Every source record becomes 1 `import_raw` row, unchanged:

| field | type | used for |
|---|---|---|
| `raw_id` | INTEGER PK | key |
| `source_kind` | TEXT | `session_ledger` (`<state>/<project>.json`), `worktree_claims` (`<state>/worktrees/<hash>.json`), `pending_mail` |
| `source_path` | TEXT | the file it came from |
| `source_key` | TEXT | `record_id`, claim `id` or mail `id` |
| `raw_json` | TEXT | the record exactly as read |
| `imported_at` | TEXT | when |
| `mapped_to` | TEXT NULL | `tasks:<id>`, `workers:<id>`, `worktrees:<id>` |
| `map_error` | TEXT NULL | why it could not be mapped; the row stays for a human |

The source files are not deleted or changed. A second import skips a
(`source_kind`, `source_key`) pair it already has.

### 11.2 Stage 2: typed rows

- Every typed table gets `origin TEXT` (`native` or `import`) and
  `import_raw_id INTEGER NULL`.
- Required fields are enforced only for native rows:
  `CHECK (origin = 'import' OR <field> IS NOT NULL)`. An imported row may
  have no PID, no session, no task file.
- 1 synthetic `runs` row per old orchestrator workspace (or 1 per project
  when no workspace is known), `status = done`, slug `imported-<date>`.
- 1 old worker record becomes 1 `workers` row and 1 `tasks` row: the task
  text becomes `title`, the plan slug becomes `task_file` when the file
  still exists, the tier becomes `primary_persona`.
- Old states map like this:

| old record | imported `workers.status` | imported `tasks.status` |
|---|---|---|
| `done` with a `done` event | `done` | `done` |
| `done` from an exit, no `done` event | `incomplete` | `queued` is wrong for old work, so `cancelled` with `summary = "imported: ended without horch done"` |
| `working`, pane gone | `incomplete` | the same `cancelled` rule |
| `failed`, `launch_failed` | `launch_failed` or `incomplete` | the same `cancelled` rule |

- Old claims become `worktrees` rows. The import then looks at disk: does
  the path exist, how many commits is the branch ahead of its base, how
  many files are dirty, how many bytes. Each fact goes in
  `import_findings`.

### 11.3 `import_findings`: work that never landed

| field | type | used for |
|---|---|---|
| `finding_id` | INTEGER PK | key |
| `kind` | TEXT | see below |
| `project_id`, `run_id` | TEXT NULL | where it was found |
| `task_id`, `worker_id`, `worktree_id` | TEXT NULL | what it is about |
| `created_at` | TEXT | when the import recorded it |
| `detail` | TEXT | facts: branch, ahead count, dirty files, bytes, the old summary |
| `status` | TEXT | `open`, `requeued`, `dismissed` |
| `decided_by`, `decided_at`, `decision_note` | TEXT NULL | who chose what, and why |

Kinds:

- `worktree_unlanded`: the claim is `open` or `unlanded` and the branch
  has commits not on its base.
- `worktree_orphan`: a folder under `.worktrees/` that git knows but no
  claim names. It is reported, never deleted by the import.
- `done_not_landed`: the record says `done` but its claim did not land,
  or the summary has `UNLANDED:`.
- `ended_without_done`: the agent exited or the pane vanished before
  `horch done`.
- `dirty_worktree`: uncommitted files in a worktree.
- `disk_heavy`: a worktree over 1 GB.

### 11.4 Talking with the orchestrator about it

- `horch ledger unfinished [--project <path>] [--json]` lists every open
  finding with its facts, grouped by run, newest first.
- The orchestrator reads it and discusses each item with the operator:
  what was meant to land, what is still worth doing.
- `horch ledger reopen <finding> --file <ticket> --primary <persona>`
  queues a native task for it. The finding becomes `requeued`, and the
  new task's claim prints the old worktree, branch and transcript path so
  the worker can build on them.
- `horch ledger dismiss <finding> "<reason>"` closes it. Dismissing a
  `worktree_unlanded` finding offers `--cleanup`, which removes that 1
  registered path only.
- Native runs feed the same command: a native task that ends `cancelled`
  with an open worktree, or a reaped worker whose replacement never
  finished, shows up in `ledger unfinished` too.

## 12. Decisions

| question | decision |
|---|---|
| A worker process is gone | reap at the next check; no 3-round wait (section 10) |
| Child processes of an agent | not tracked; the exact pane close ends them (section 10) |
| Old JSON ledgers | imported: raw first, typed after, findings for unlanded work (section 11) |
| Watching the orchestrator | the operator watches it; it waits silently for horch to wake it (section 9) |
| Prior transcript for a replacement | always a file path; the worker reads it in chunks |
| Quota | a warning to the operator only; spawning goes on unless redirected |
| Database | SQLite at `~/.horch/ledger.sqlite3` on every OS |
| Where work lands | the run branch the orchestrator created; 1 PR from it into the main branch, updated by every task |
| Finish steps | check, comment-sweep, code-sweep, complexity-sweep, recheck, land, pr, cleanup - in order, evidence-checked, none skippable (5.5) |
| code-sweep reviewers | ledger reviewer tasks, not subagents: workers never start subagents |
| Who spawns workers | horch, under 4 capacity guards; the orchestrator is woken only when a decision is needed (5.8, [ADR 0233](../adr/0233-horch-spawns-workers-for-startable-tasks-under-capacity-limits.md)) |
| Who merges the run PR | the operator, unless the operator started the fleet with `--auto-merge`; then `horch ledger run merge` checks 6 conditions first (5.8, [ADR 0234](../adr/0234-a-run-has-1-pull-request-and-horch-merges-it-only-when-the-operator-opted-in.md)) |
| A task with no commit | finishes `done` with its outputs recorded, not parked `unlanded` (5.8, [ADR 0235](../adr/0235-no-commit-tasks-with-check-none-finish-as-done-with-recorded-outputs.md)) |
| Cleanup safety | never `--force`, never `-D`; refuse unless the remote has the commit and the worktree is clean |
