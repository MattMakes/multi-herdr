# How the fleet builds this repo

Much of this repository was built by a horch fleet working on itself. This
page tells you how an orchestrator runs a batch of work ("a run"), so you can
read its files, join it as a worker, or run one yourself.

## Roles

| role | who | commands |
|---|---|---|
| orchestrator | 1 pane, started by `horch fleet` | `horch ledger` (queue, board, holds, gate, close), `horch workflow`, `horch review`, `horch spawn`, `horch tell`, `horch route`, `horch inbox`, `horch fleet stop` |
| worker | 1 pane per task, started by `horch spawn` | `horch ledger claim`, `horch ledger progress`, `horch tell orchestrator`, `horch ledger finish`, `horch ledger done`, `horch ledger handoff` |

The worker briefing is `teammates/_base/fleet-worker.md`; the orchestrator
briefing is `teammates/_base/fleet-orchestrator.md`; the orchestrator's
playbook is the bundled skill `skills/orchestrate/SKILL.md`. A worker never
starts a subagent. A worker that needs more hands sends `QUESTION:` to the
orchestrator, and the orchestrator spawns another pane.
`horch inbox` lists the reachable roles, then prints and acknowledges pending
messages, and ends with `N messages acknowledged`. `--roles` lists roles only.
`--peek` prints messages and leaves them pending. Inside a fleet, only the
registered orchestrator pane acknowledges the orchestrator's mail: another pane
gets the messages as with `--peek`, and 1 stderr line that says so. A worker's
`inbox` prints and acknowledges only the mail to its own role.

The role list includes agent state and unanswered questions. `horch peek
<role> --lines 20` reads recent pane output without typing. A relay write does
not acknowledge a message; only `inbox` does. The courier keeps retrying pending
mail and pauses with an operator notification when Claude needs `/login`.

Every mail line shows its mail id: `[<role> #<id>] <KEYWORD>: <text>`. A
redelivery repeats the id. The orchestrator answers 1 question with
`horch tell <role> --answers <id> "<text>"`, and the worker sees
`[orchestrator re #<id>] <text>`. A tell without `--answers` closes no
question.

The operator starts the orchestrator with no task. Its briefing ends with
"Acknowledge and await further instruction.", so it acknowledges the briefing
and waits for the operator's first message. Pull is the only dispatch model:
`horch spawn` takes no task text, and a worker claims its task from the task
ledger. A one-off goes through `horch ledger task "<title>" --persona <p>`.
The 1 exception is a `spawn_only` controller, such as `skill-importer`, that
sends a brief to a role with `horch_access: report`: a report pane cannot run
`horch ledger claim`, so the brief is its task.

## Task ledger runs

Every run is driven by the task ledger (`docs/specs/task-ledger.md`). The
orchestrator only queues work, and workers claim it:

| step | who | command |
|---|---|---|
| write the spec and the tickets | spec-writer, ticket-writer | `ai_docs/plans/<slug>/spec.md`, `ai_docs/plans/<slug>/tickets/` (format: `docs/specs/ticket-format.md`) |
| check the tickets | orchestrator | `horch ledger add-map --dry-run <MAP.md>` |
| create the run and its run branch | orchestrator | `horch ledger run new <slug> [--check "<cmd>"] [--no-push]` |
| plan a workflow's tickets | orchestrator | `horch workflow list`, `horch workflow plan <id> --scope <s> --request "<text>" --out <dir>` (also prints the `horch ledger run new` line for the map) |
| queue the tickets | orchestrator | `horch ledger add-map <MAP.md>` or `horch ledger add --file <ticket> --primary <persona>` |
| queue a one-off | orchestrator | `horch ledger task "<title>" --persona <p> [--file <ticket>] [--check "<cmd>"\|none]` |
| spawn exactly the workers needed | the watchdog; the orchestrator when automatic spawning is paused or refuses | `horch ledger auto-spawn status`, `horch ledger plan-workers`, then `horch spawn <persona>` |
| take a task | worker | `horch ledger claim` (prints the ticket snapshot, then the path) |
| record milestones | worker | `horch ledger progress "<text>"` |
| list every complexity finding before finish (exit 0 none, 1 findings, 2 no analysable file) | worker | `horch ledger complexity [--json]` |
| finish: the run's steps (all 8 under `--verify full`: check, comment-sweep, code-sweep, complexity-sweep, recheck, land, pr, cleanup) | worker | `horch ledger finish` (again after each fix) |
| close the task | worker | `horch ledger done "<summary>"` |
| hand the task to a fresh worker | worker | `horch ledger handoff <path>` |
| read the board | anyone | `horch ledger status` (exit 0 = the run is settled) |
| hold a task, or release a hold or a workflow gate | orchestrator | `horch ledger hold <T-n> "<reason>"`, `horch ledger requeue <T-n> "<reason>"` |
| do a step that `status` names as yours | orchestrator | `horch ledger orchestrator-step show <T-n>`, `horch ledger orchestrator-step done <T-n> --result <file>` |
| see a team and its notes | all | `horch ledger show <T-n>` |
| ask and answer a workflow gate with a default answer | orchestrator | `horch ledger gate ask <T-n>`, `horch ledger gate answer <T-n> yes\|no` |
| repair a queued task | orchestrator | `horch ledger set-check <T-n> "<cmd>"\|none --reason "<why>"`, `horch ledger refresh <T-n>` |
| let a task change 1 more path | orchestrator | `horch ledger task-own add <T-n> <path> --reason "<why>"` |
| land a group whose last open task was cancelled | orchestrator | `horch ledger group land <group>` |
| review a spec, a map or a ticket with the operator | orchestrator | `horch review <file>`, `horch review check <file>`, `horch review answer <id> "<text>"` |
| run the whole-run gate | orchestrator | `horch ledger run gate [--check "<cmd>"]` |
| close the run | orchestrator | `horch ledger run close [--pr-declined "<reason>" \| --abandon "<reason>"]` |

A run has a default check (`run new --check`). A ticket with no `**Check:**`
inherits it. A task with no check does not land, unless its ticket says
`**Check:** none`. `run close` needs a settled run, a passing gate on the
run-branch tip, and a merged or declined PR. The operator merges the PR, or
the orchestrator does with `horch ledger run merge` when the operator started
the fleet with `horch fleet --auto-merge`.

`horch ledger finish` spawns the code-sweep reviewers itself and sends the
orchestrator 1 NOTE that names them. A ticket's `**Review:**` sets the rounds
(none 0, light 1, full at most 3). Rounds 2 and 3 review only the change since
the last reviewed tree, with `codex-reviewer-light` and
`architect-reviewer-light`. Findings keep their `F<n>` id in every round. The
author answers in the answers file (`F<n>: <reason>`), and the next round's
reviewers write `- F<n> accepted` or `- F<n> rejected: <why>` under
`## Answers`.

A workspace holds at most 1 active run that is not a solo run. A spawn with
no `--run` joins only the active run of its own workspace. A run made outside
herdr by an older horch has no workspace id and needs `--run <slug>`. One-off
tasks go to the solo run of the workspace, which takes its name from the title
of its first task: `solo-<title>`.

On the `hc` backend (`herdr-core` + `herdr-app`), a running fleet keeps going
when the Herdr app window is closed: reads, `horch tell`, mail delivery, the
watchdog, `horch done`, and `horch spawn` (falling back to labelled `hc run`
terminals that Herdr adopts into the fleet's space when the window reopens) all
talk directly to `herdr-core`. Starting a new `hc` fleet requires an open Herdr
app window; `horch doctor` warns without failing when the core is running and
the window is closed.

The watchdog respawns a dead orchestrator: at most 1 time in 10 min and 3
times in a run, never after `horch fleet stop` or `run close`. The new
orchestrator first reads its handoff file
`<state_root>/handoffs/<workspace>/orchestrator-whats-next.md` (the older
`ai_docs/handoffs/orchestrator-whats-next.md` when only it exists), then
`ai_docs/plans/<run>/decisions.md`, then `horch ledger status`. An
orchestrator launch claims its run: it records the workspace and clears a
recorded stop. When several runs could be its own, it names them and takes
none, and `horch ledger run claim <slug>` takes 1. A run never leaves a live
orchestrator. The `Orchestrator` line of `horch ledger status` shows the
respawns and the stop.

`horch worker` records the supervisor's and the agent's PIDs and checks in
every 30 s. A watchdog checks every working worker every 10 minutes and
reaps a worker whose process is gone or that shows no progress for 3
checks (a running background program of the worker holds that back for up
to 6 h); its task is queued again first, and the replacement
(`horch spawn <persona> --replaces <worker>`) gets the dead worker's
transcript path and worktree. `horch ledger stop` stops 1 worker;
`horch ledger cancel` and `run close --abandon` stop the worker of each task
they cancel. `horch ledger unfinished` lists past work that never landed,
including the history imported from the old JSON ledgers
(`horch ledger import`). Session records live in the `session_records`
table of the task ledger; `import` copies an old JSON session ledger there
once.

An outstanding review, unanswered question or `progress "waiting: ..."` note
gives a worker a waiting reason and deadline. These waits suspend stall counting
while valid. The counter starts fresh after the wait ends; a gone agent is
still reaped immediately. Status lists the reason and age.

Use `horch ledger worktree new <name> --from <ref>` for a different base, and
`horch ledger worktree scratch <name>` for work that will not land. Drop a clean
tree with `horch ledger worktree drop <name> --reason "<why>"`; use
`--keep-branch` to retain unique commits. No command forces removal.
A worktree that no step takes to an outcome is decided in a worktree triage
(see "Worktree triage").

### The variables of a check

The check of a Codex pane, and of a sandboxed Claude pane with
`horch_access: full`, runs in the Codex sandbox. It gets only these variables:

- `HOME`, `LANG`, `LC_ALL`, `LC_CTYPE`, `LOGNAME`, `PATH`, `SHELL`, `TEMP`,
  `TMP` and `USER`, when horch has them
- the variables that Codex sets for its sandbox and its network proxy
- the variables that horch sets: `TMPDIR`. For a Codex pane also
  `UV_CACHE_DIR`, and `CARGO_HOME` when the state root has a `cargo` folder. For
  a Claude pane also `GIT_CONFIG_GLOBAL`

A check that needs another variable sets it in its command, for example
`JAVA_HOME=/opt/jdk ./gradlew test`. Put no secret there, because the ledger and
the log keep the command. The complexity sweep of these panes gets the same
variables. A `run` hook of a Codex pane gets them too, but not `UV_CACHE_DIR`
and `CARGO_HOME`. The check of another pane gets the environment of its worker.

## Worktree triage

A worktree is *parked* when no step takes it to an outcome: its worker did
not land it (`horch ledger done --unlanded`), its task was cancelled, its run
was abandoned, its cleanup failed, or git knows a folder under `.worktrees/`
that the ledger does not. A parked worktree is often the only copy of work
that cost real time, and each one holds a full checkout and its build output.
The operator decides what happens to each one. Code collects the facts and
applies the decisions; the `worktree-steward` teammate adds judgement.
A worktree whose task is queued, running or landing is not parked. An open
worktree with no task, such as a scratch worktree, is not parked while its run
is active.

| step | who | command |
|---|---|---|
| list the parked worktrees with their facts | steward | `horch worktree triage` (`--json` for machines) |
| show the facts, a relevance, a suggestion and a reply table | steward | (in its pane) |
| fill `Decision` (and `Direction` for `FINISH` and `PR`) | operator | (in the steward's pane) |
| run the decisions | steward | `horch worktree triage apply <file>` (`-` reads stdin) |
| bring an archived or trashed folder back | anyone | `horch worktree restore <name>` |
| delete trash refs older than 30 days | anyone | `horch ledger gc` |

`horch fleet` runs the triage at start. When it finds 1 or more parked
worktrees, it spawns `worktree-steward` in a worker tab.
With none, no steward starts. The orchestrator does not run the triage. When
a worktree with work in it is parked later and no steward runs, the
orchestrator gives the operator its path and the command
`horch worktree triage`.

Each row of `horch worktree triage` has an ID (`W1`, `W2`, ... in name order)
and: the task, findings and origin; the branch, path and base; the created,
last commit and newest file times; the disk use and its ignored share (build
output); ahead and behind the base; the diffstat and its 3 largest paths; the
modified, staged and untracked counts, with the 3 largest untracked files;
`superseded` (every commit has a patch-equivalent commit in the base, from
`git cherry`); the conflict count of a merge into the base (`git merge-tree`);
the last finish step; and why it is parked.

A folder that is not the root of a git worktree has the mark `not a worktree`
with the reason (`not_a_worktree` in the JSON). Its row shows no git facts and
suggests `KEEP`. `apply` refuses each other decision for it and changes
nothing.

The reply is a markdown table with the columns `ID`, `Worktree`, `Suggested`,
`Decision` and `Direction`. Code parses it, never a model. `apply` refuses the
whole reply, and runs nothing, when a line has an unknown ID, a `Worktree`
that no longer matches its ID, an empty or unknown decision, a `FINISH` or
`PR` with no `Direction`, a `PR` with no `gh` or no git remote, or an ID that
appears twice. Each error names its line.

| decision | effect |
|---|---|
| `LAND` | Commits the uncommitted files, then rebases the branch onto the branch that the main checkout has checked out. On the default branch (`main`, `master` or `origin/HEAD`) that branch does not move: the work goes to a new branch `land/<name>`. On a feature branch, that branch fast-forwards under the land lock. Then the folder is removed. A conflict changes nothing and reports `conflicts: choose FINISH`. |
| `PR` | Pushes the branch, opens a pull request with the first line of `Direction` as its title and `Direction` as its body, then archives the folder. Offered only when `gh` and a git remote exist. |
| `FINISH` | Writes `Direction` to `ai_docs/triage/<name>.md` and queues a task with it as the brief (`--primary <persona>`, default `opus`). The task inherits the worktree, and the orchestrator is woken. Needs an active run. |
| `ARCHIVE` | Commits the uncommitted files, writes `refs/horch/archive/<name>` at the tip, removes the folder and keeps the branch. `horch worktree restore <name>` makes the folder again. |
| `KEEP` | Changes nothing. The row comes back at the next triage. |
| `DELETE` | Commits the uncommitted files, writes `refs/horch/trash/<name>/<UTC time>` at the tip, removes the folder, then deletes the branch once the trash ref is read back at the tip. `horch ledger gc` deletes the trash ref after 30 days; until then `horch worktree restore <name>` brings it back. |

A superseded row suggests `DELETE`. A row that does not merge clean suggests
`FINISH` or `ARCHIVE`, never `LAND`. Ignored files are never committed: an
`ARCHIVE` or `DELETE` drops build output and keeps everything else.

The rules: no git call forces (`git worktree remove` without `--force`,
never `git branch -D`). Before a folder is removed, `unsafe_to_remove`, or an
archive or trash ref that holds the tip, proves that no commit and no
uncommitted file is lost. A failed decision deletes nothing: the row becomes
`cleanup_failed` with the reason, and has no decision. `LAND` never moves the
default branch. Only `gc` deletes a ref that may hold the only copy of a
commit, and only a trash ref older than 30 days.

Each decision is recorded on the worktree row (`decision`, `decided_at`, and
`archive_ref` and `bytes_freed` where they apply) and as a ledger event. An
open `import_findings` row of the worktree closes: `requeued` for `FINISH`,
`dismissed` for the others. `ARCHIVE` and `PR` leave the row `archived`;
`DELETE` leaves it `trashed`.

`horch ledger run close` refuses while a parked worktree of the run is on
disk with no decision, and names `horch worktree triage`. `--abandon` cancels
the open tasks first, then refuses the same way; the run stays active until
each worktree has a decision. `horch ledger status` prints a
`Parked worktrees: <count> (<disk>, measured <age> ago)` line. The disk is the
size `horch worktree triage` stored at its last run, and `<age>` is the age
of the oldest measurement; `status` walks no folder. Rows that triage has not
measured add `; <n> not measured`. With no measurement the line says
`(disk not measured; run horch worktree triage)`.

## Tickets and plan files

The tickets are the contract. They live in the plan folder of the run, in
`ai_docs/plans/<slug>/tickets/`, beside the spec
`ai_docs/plans/<slug>/spec.md`. They are useful only while the feature is
built: when it lands, a decision at the level of an ADR goes into the
decision records of the project, and the plan folder does not merge as
documentation. Each ticket starts with the field block of
`docs/specs/ticket-format.md`. `add-map` stores a snapshot of each
ticket, and the claim prints it. A worker edits only the `**Own:**` paths of
its ticket. A worker that needs another file asks first.

A change that the operator can see adds 1 file, `changelog.d/<kebab-slug>.md`,
and its ticket owns that file. No task edits `CHANGELOG.md`, so parallel tasks
do not conflict on it. The release joins the fragments (format:
`changelog.d/README.md`).

### Judge the god files before you queue

A file that many tasks change makes them wait on each other. Whether to split
it first is a judgement, not a rule
([ADR 0238](adr/0238-contention-rules-live-in-1-module-and-god-file-evidence-never-refuses-a-map.md)):

1. The ticket-writer runs `horch ledger add-map --dry-run <MAP.md>` and reads
   `God-file evidence`: the numbers from this map, the past runs and git history.
2. The ticket-writer writes `break down` or `leave`, with 1 sentence of reason,
   for each file under `## God files` in `MAP.md`. A file to break down gets a
   first ticket with `**Breaks down:** <path>`. It runs alone and lands first,
   and the later tickets own the split files.
3. The orchestrator runs the dry run again and reviews the judgements with the
   operator, the files with no judgement first. Both can change a judgement.
4. The orchestrator queues the map. The evidence never refuses a map. A format
   error does.

`ai_docs/` is local scratch. It is not in git (no commit holds it), so a
fresh clone has no `ai_docs/`. A run keeps its notes there, in `ai_docs/plans/<run>/`:

| file | what it holds |
|---|---|
| `00-conventions.md` (or `00-common.md`) | the rules every unit follows: sources, the branch mode, shared files, the gate, hard rules |
| `decisions.md` | the operator's decisions, their reasons and the rejected options |
| `prd.md` | optional: the product requirements that the `grill` skill writes before the interview when the need is not clear yet: problem, evidence, users, hypothesis, metrics, scope, milestones and risks |
| `brief.md` | the operator's idea in their words, a link to the PRD, the decisions settled in the `grill` interview and what is out of scope; the input of the spec-writer task |
| `<unit>-impl.md` | optional: a detailed implementation plan a planner wrote for an executor |

## Session start, friction notes and retros

At the start of a session the orchestrator asks the operator 1 question with
4 options: grill a document, a spec or an idea; do a retro of a recent run;
get ideas for what to do next; or something else. It does not ask on a
respawn, when a run of the project has open tasks, or when the operator's
first message already names the work.

| option | what runs | result |
|---|---|---|
| grill | the orchestrator, with the `grill` skill | `ai_docs/plans/<slug>/brief.md`, with a `prd.md` when the need is not clear yet, then spec and tickets |
| retro | a `staff-engineer` task, with the `retro` skill | `ai_docs/reflections/<run>/retro.md` |
| ideas | a `staff-engineer` task, with the `decision-options` skill | `ai_docs/plans/next/options.md` |

A worker records durable friction when it hits it:
`horch note "FRICTION <blocker|major|minor>: <title>. <details>"`. The note
goes to the worker's ledger record. A retro reads those notes together with
what the ledger recorded for the run (attempts, requeues, held tasks, failed
checks, review findings). The operator approves each proposal. An approved
friction item becomes a GitHub issue with the label `friction`; the issue is
the record, and closing it resolves the friction.

## Phases and skills

A spawn can name a phase: `research`, `plan`, `implementation` or
`validation`. The phase selects a catalog of bundled skills (for example
`execute`, `tdd`, `debug`, `check`, `handoff` for implementation). A
teammate's own `skills:` attach by name, whatever the phase. See
[phase-skills.md](phase-skills.md).

A planner (for example `staff-engineer`) works in the plan phase and writes a
plan, not the deliverable. The orchestrator then hands the plan to an
executor in the implementation phase.

## Branch modes

### Ledger worktree mode (current)

In a task ledger run, each task gets its own worktree and branch, and
`horch ledger finish` lands it. The tasks of a group share 1 worktree instead
(see "Shared-worktree groups").

- The claim tells the worker when to make the worktree. The worker runs
  `horch ledger worktree new <name>` and works in the path it prints. The
  branch starts from the run branch, or from `--from <ref>`. The ledger
  records the row, so `finish` can check, land and clean it up.
- A worker never runs `git worktree add` or the plain `horch worktree new`
  in a ledger run. A worktree that the ledger does not record is never
  checked or landed.
- `horch ledger worktree scratch <name>` makes recorded throwaway work that
  never lands. `horch ledger worktree drop <name> --reason "<why>"` drops a
  clean worktree that will not land.
- Worktrees live under `.worktrees/` in the main checkout. Each builds its
  own `target/` (2 to 8 GB). Never share one `CARGO_TARGET_DIR` between
  worktrees.
- A worker commits exact files in its worktree, then runs
  `horch ledger finish`. Its `land` step rebases the branch on the run
  branch, runs the check again, and fast-forwards the run branch. Its
  `pr` step writes the task's section in the run's 1 pull request. Its
  `cleanup` step removes the worktree.
- Nobody runs `git checkout` or `git switch` in the shared main checkout.

### Shared-worktree groups

2 to 4 tasks of the same wave and the same blockers, with `Own` paths that do
not overlap, can share 1 worktree, 1 branch and 1 `target/`. `add-map` puts
them in a group. A `**Worktree:**` line in a ticket or a bullet under
`## Worktree groups` in `MAP.md` changes the group. `docs/specs/ticket-format.md`
section 3.2 has the conditions, and
[ADR 0240](adr/0240-disjoint-tasks-share-a-worktree-with-isolated-index-commits-and-group-close.md)
has the reasons.

- The claim names the group and prints the `Own` list. The worker runs
  `horch ledger worktree new <group>`. The first worker creates
  `.worktrees/G-<group>/`, and the others join it.
- A worker commits only with
  `horch ledger commit -m "<message>" -- <path> <path>`. The command uses an
  index of its own, and refuses a path outside the `Own` list of the task.
- A worker never runs `git add -A`, `git commit -a`, `git stash` or
  `git reset --hard` there: they change the work of the other workers.
- A worker that needs another file sends `QUESTION:`. The orchestrator asks the
  task that owns the file to edit it, or runs
  `horch ledger task-own add <T-n> <path> --reason "<why>"`. The command refuses
  a path that another task in work, or an open task of the group, owns.
- `horch ledger finish` runs the check and the sweeps for 1 task. When the check
  fails while another task has uncommitted files, it runs again on a clean copy
  of `HEAD`, and that result counts.
- The group lands once. The `finish` of the last open task runs `recheck`,
  `land`, `pr` and `cleanup` for all of them. When that last task is cancelled
  instead, the orchestrator runs `horch ledger group land <group>`. Work that a
  cancelled task left there lands only with `--with-cancelled` and a reason.

The Run Board shows a group in the Triage lanes `By worktree` and as a
`G-<group>` badge in Check-in.

### Shared-checkout mode (`horch ledger add --shared`)

A task queued with `--shared` works in the main checkout, not a worktree.
It is for repositories where worktrees are impractical (large game assets,
Godot imports). The ledger enforces these limits (#166):

- At most 1 shared task runs at a time. A 2nd shared task waits with
  "exclusive: shared checkout".
- The main checkout must be on the run branch. Otherwise `finish` refuses
  and prints the `git switch <run branch>` line for the orchestrator.
- `check` needs a clean checkout, and `land` needs at least 1 commit since
  the claim.

In this mode:

- Scratch repos for experiments go in `.worktrees/_scratch/`, which is
  git-ignored and inside the trusted project folder. Never use `/tmp`.
- A worker edits only the `**Own:**` paths of its ticket.
- The tree must compile at every commit. Never leave a half-edited `.rs`
  file while you wait.
- A worker commits only its own paths:

  ```bash
  git commit -m "<Area>: <what changed>" -- <path> <path>
  ```

  A pathspec commit does not pick up the staged or unstaged changes of another
  worker. Never run `git add -A`, `git add .`, `git commit -a`, `git stash`,
  `git reset` or `git rebase`. Never run `git checkout -- <path>` on a file
  you do not own.
- After each commit, the worker runs `git show --stat HEAD`. Every file in it
  must be the worker's own.
- If git reports that `index.lock` exists, wait 2 s and retry. Never delete it.
- Warning: never run tests or the gate under `git rebase -x` or a git hook.

### Plain worktree mode (no ledger run)

A fleet that does not use a ledger run gives each unit its own branch and
worktree with the plain `horch worktree` commands.

- The orchestrator owns 1 integration worktree on the run's branch. Nobody
  else edits, commits or builds there.
- Each unit gets its own branch in its own worktree, created from the
  integration branch:

  ```bash
  horch worktree new <unit>
  cd <the path that horch prints>
  ```

- The orchestrator removes a worktree as soon as its unit merges.

When a unit is complete, the worker runs
`horch worktree land --check "<gate command>"`. The command rebases the
branch, runs the gate, fast-forwards the integration branch, and removes the
worktree. On a conflict, the worker rebases, runs the check, and runs the land
command again. `horch done` refuses while the worker has an open claim.
`horch done --unlanded "<reason>" "<summary>"` is the last resort. It keeps
the branch and reports it to the orchestrator. In a ledger run it parks the
task with its worktree; its dependents wait, and `horch ledger requeue`
resumes it on the same worktree.

Shared files (for example `skills/copied.json` and `skills/README.md` for a
copied skill) get lines from several units. Each unit
adds its lines in alphabetical order and keeps both sides at a rebase conflict.
A new own-text skill changes neither of the 2 skill files. In
`crates/*/tests/all.rs`, git keeps both sides itself (`merge=union` in
`.gitattributes`).

## Reports

Each unit writes a report to `ai_docs/reports/<run>/<unit>.md`. The
report is local scratch and the worker does not commit it; the `horch done`
summary carries the result. A report
holds: what changed, decisions and why, what was dropped, every oracle or
golden change with a diff summary, gotchas, what was verified only against a
fake, and follow-ups outside the unit's scope. Reports are the best place to
learn why the code is the way it is.

## Messages

Every `horch tell`, `horch ledger progress` and `horch ledger done` message uses Simplified
Technical English: short sentences, active voice, 1 fact per sentence. A
report starts with the role tag and 1 keyword:

```
[opus-35] DONE: The report is at ai_docs/reports/x.md. I changed 2 files. Tests pass: 14 of 14.
[opus-35] QUESTION: I need 1 decision before I edit src/parse.rs. ...
```

The keywords are `ready`, `DONE:`, `BLOCKED:`, `NOTE:` and `QUESTION:`. The
rule lives in the 2 briefings in `teammates/_base/`.

## The ai_docs map

`ai_docs/` is local scratch and is not in git. Its directories:

| directory | holds |
|---|---|
| `ai_docs/plans/<run>/` | plans: 1 directory per run |
| `ai_docs/reports/<run>/` | reports: 1 directory per run |
| `ai_docs/checkpoints/<run>/` | execution-state snapshots for a resumed run |
| `ai_docs/reflections/<run>/` | `retro.md`: the findings of a retro of the run, each with its evidence and 1 proposal |

The reference specs of horch are not in `ai_docs/`. They are in `docs/specs/*.md`.
Their requirement tables hold the IDs that the coverage check reads.

## Never use an API key

Every `claude` run uses the operator's claude.ai login. Never read, set,
export or pass `ANTHROPIC_API_KEY`. If you run `claude` yourself, remove it:
`env -u ANTHROPIC_API_KEY claude ...`. horch itself removes it from every
child process (`FORBIDDEN_ENV` in `crates/horch-core/src/harness/launch.rs`).
