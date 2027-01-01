# horch fleet

A horch fleet is 1 orchestrator and the workers it spawns in herdr panes,
coordinated through the task ledger, to turn vetted ideas into work landed
on the main branch.

## People and sessions

**Operator**:
The human who talks with the orchestrator, vets ideas and answers its
questions.
_Avoid_: user, invoker

**Orchestrator**:
The 1 agent session per run that turns vetted ideas into queued tasks and
spawns workers; it does not do the work itself.
_Avoid_: lead, manager

**Orchestrator session**:
1 conversation of an orchestrator, with 0 or more runs.

**Interrupted**:
An orchestrator session for which horch found no live process, or whose pane
holds another session.

**Unknown**:
An orchestrator session whose liveness horch cannot tell; horch asks before
it resumes.

**Takeover**:
A fresh orchestrator that continues the runs, open tasks, and last handoff of
an interrupted orchestrator session.

**Worker**:
1 agent process life in 1 pane, with 1 supervisor PID, 1 agent PID and 1
session, that claims at most 1 task and exits when it is finished.
_Avoid_: agent (alone), seat, slot

**Persona**:
The teammate a worker runs as (model, effort, briefing), named on a task as
the primary or fallback that may claim it.
_Avoid_: tier, worker type, role

**Role**:
A worker's address in a workspace, such as `sonnet-feature-3`, used by
`horch tell`.
_Avoid_: name, persona

**Pane host**:
The terminal multiplexer and window system that owns a fleet's workspaces and
panes: either the `herdr` TUI server or `herdr-core` (`hc`) plus the Herdr
desktop app (`herdr-app`), reached in code through one `PaneHost` handle.

**Worker tab**:
A tab named `workers <N>` that horch opens for workers, with at most 6 of
them in 2 rows and 3 columns. The orchestrator is never in one.
_Avoid_: overflow tab, tab 1, tab 2

**Backend**:
Which pane host owns a fleet or process (`herdr` or `hc`), resolved once in
`RuntimeContext` from `--backend` / `HORCH_BACKEND` / pane identity and
recorded on every execution record and task-ledger worker row.

## Work

**Idea**:
Something the operator wants built, discussed with the orchestrator until
it is vetted; a vetted idea becomes a spec and tickets.

**Ticket**:
The file (and optionally the tracker issue) that describes 1 unit of work
for a worker to read.
_Avoid_: plan file, issue (alone)

**Task**:
The ledger's record of 1 ticket: who may claim it, what blocks it, its
state and its attempts.
_Avoid_: job, unit, assignment

**Run**:
1 orchestrator session's body of work: its tasks, its run branch and its 1
pull request.
_Avoid_: session, batch

**Run branch**:
The integration branch the orchestrator creates from the main branch for a
run; every task of the run lands on it.
_Avoid_: integration worktree, feature branch

**Attempt**:
1 worker's try at 1 task; a task retried after a dead worker has a new
attempt with a new worker.

**Claim**:
A worker taking the next task whose persona matches its own.
_Avoid_: assign, pick up

**Finish step**:
1 of the ordered, evidence-checked steps every attempt passes before it
can be done: check, comment-sweep, code-sweep, complexity-sweep, recheck, land, pr,
cleanup.
_Avoid_: gate (alone), post-step

**Land**:
Putting a task's commits on the run branch by rebase and fast-forward, and
pushing it.
_Avoid_: merge

**Finding**:
A fact the import found about past work that did not finish as intended,
such as a worktree that never landed.

**Error report**:
A task that a worker queues with `horch ledger debug` for an error outside
its own task. A `debugger` fixes it while the worker continues.
_Avoid_: debug task, bug ticket, finding

**Operator hold**:
A queued task that waits for the operator because the orchestrator ran
`horch ledger hold`. It records `held_reason` `operator: <reason>` and
leaves the startable list until `horch ledger requeue` releases it.
_Avoid_: pause, freeze, blocked task

**Workflow gate**:
A queued task that waits at an operator question from the `Gate` column of
its `MAP.md` row. It records `held_reason` `gate: <question>`, and
`horch ledger requeue` opens it. The gate of a fan-out phase opens with
`horch ledger add-map <map> --into T-n` instead.
_Avoid_: gate (alone), approval step, DDD gate

**Gate with a default**:
A workflow gate whose cell also names an answer and a time, for example
`operator (default yes after 30s): Create a demo video of the changes?`. The
time starts when the last blocker is done. `horch ledger gate ask` restarts it
1 time, and `horch ledger gate answer T-n yes|no` records the answer. With no
answer, the watchdog applies the default.
_Avoid_: timed gate, auto-approve

**Local-only run**:
A run with no remote: land never pushes its run branch, and it has no `pr`
finish step. `horch ledger run new --no-push` makes one when `origin`
exists.
_Avoid_: offline run, private run

**Review page**:
The local web page that `horch review <file>` serves on `127.0.0.1`, where
the operator reviews a spec or a ticket map step by step.
_Avoid_: review UI, review TUI

## Application recreation

A unit here is 1 selected capability in a recreation run. It is not a
task-ledger **Task**. The sides `C` (contaminated), `D` (drafts) and `K`
(clean) are the 3 separate data roots of a clean-room run.

**Capability**:
1 thing an application does for its end user, with a behavior rule and a
test.

**Capability list**:
All capabilities the tool found in 1 application, with their dependencies,
asset slots, and coverage unknowns.

**Capability comparison**:
The report of the difference between 2 capability lists (`only-outside`,
`only-inside`, `in-both`).

**Outside app**:
The third-party git repository or web application that the tool reads and
observes.

**Internal app**:
The clean-room rebuild in its own git repository that the operator owns and
that never depends on the outside app.

**Observer**:
The contaminated-side clean-room role (`intake-observer`) that plans
sandboxed runs of the outside app. The operator runs each plan.

**Scenario**:
A recorded, redacted series of inputs and observable results for 1
capability. In the stand-in bundle, it names the units that it proves.

**Stand-in backend**:
A local offline HTTP server generated from recorded traffic so web
scenarios replay without the outside server.

**Unit**:
1 selected capability as a piece of recreation work with its own per-unit
record across `C`, `D`, and `K`. Its id is the clean id of the capability.
The ids `scaffold` and `standin` are reserved.

**Clean id**:
The id of a capability on `D`, on `K` and in the internal app: `u-` and 12
hex digits. It holds no name of the outside source.

**Scaffold**:
The reserved unit that holds the shared clean base of the internal app in
`K/out/`. Each other unit depends on it.

**Authority root**:
The folder `A` of a recreation task. It holds the record of each file that a
gate trusts and the domain incidents. No role can write it.

**Operator root**:
The folder `O` of a recreation task. It holds the GATE 1 decision, the
approved public names and the approved toolchain folders. Only the operator
writes it.

**Analysis record**:
The 1 record on `C` that an analysis command of `recreate` writes, such as
`C/flow.json`. No gate reads it, and nothing of it crosses the wall.

**Application graph**:
The static graph of a JavaScript or TypeScript app in `C/app-graph.json`:
modules, packages, entries, chunks, processes, IPC channels and native
bindings, each edge with its file and line.

**Seed**:
The literal text (a module, a channel, a route, an API path or a string) that
`recreate trace` follows through the application graph.

**Behavior basis**:
How a behavior is known: `observed`, `derived`, `inferred` or `unknown`.
`recreate evidence` checks it and the evidence ids that it cites.

**Obligation**:
A claim that the evidence of a capability requires a unit to make and a GATE
2 pass to close, in `C/obligations.json`.

**Residual unknown**:
1 record of `C/unknowns.json`: an open question with revisions, closed only
with a trusted evidence file.

**Withheld write**:
A write endpoint that the stand-in serves by static replay, because no later
read in the recording confirms it. `coverage.withheld` lists it with a reason
and a hint.

**Probe recording**:
A capture or scenario of the live app that `standin build` did not read.
`recreate standin-probe` measures the stand-in against it.

**Page check**:
A DOM assert step that `recreate scenario-compare` finds the same on the
outside app and the internal app.

**Run effects**:
The files, child processes and wall time of 1 `observe-run` run, in
`effects` of its `run.json`.

**Dead-code candidate**:
A file or bundle script that no capture or run loaded, marked
`dead_candidate` in `C/runtime-reconcile.json`. It is not evidence of a
capability.

**Path class**:
The kind of file that a triage finding is in: `product`, `test`, `fixture`,
`tooling`, `docs` or `unknown`.

**Held finding**:
A malicious finding in a test, fixture or tooling file. GATE 1 holds it as a
high finding until the operator acknowledges its id.

## Liveness

**Checkin**:
The supervisor's heartbeat: proof the worker's process is alive, not that
it makes progress.
_Avoid_: heartbeat (in user-facing text), ping

**Progress**:
Evidence that the agent is advancing its task: its own ledger call, its
transcript growing, herdr's state changing, or its working timer running.

**Proxy checkin**:
Progress the watchdog records for an agent that made no ledger call but is
visibly working.

**Watchdog**:
The 1 horch process per run that checks every working worker on a fixed
interval.

**Reap**:
Stopping a dead worker by its recorded PIDs and pane, and requeueing its
task for a new attempt.
_Avoid_: kill, clean up

## Stores

horch keeps 2 ledgers. Say which one you mean.

**Task ledger**:
The 1 SQLite file per machine (`~/.horch/ledger.sqlite3`, or
`$HORCH_LEDGER_DB`) that holds runs, tasks, workers, checks and finish
steps. Code: `horch_core::taskledger`. Read and written by every
`horch ledger` command except `horch ledger legacy`.
_Avoid_: ledger (alone), database

**Session ledger**:
The `session_records` table of the task ledger. It holds every spawned
session's record: role, pane, state, notes and its `horch done` summary.
Code: `horch_core::execution::store::ExecutionStore`. Read by
`horch sessions`, `horch context` and `horch ledger legacy`; written by
`horch spawn`, `horch note` and `horch done`. `horch ledger import` copies
the old JSON file of a project into the task ledger.
_Avoid_: ledger (alone), execution ledger

## Telemetry

**Invocation**:
1 launch attempt by `horch spawn` or `horch fleet`, recorded as 1 line in
`<state root>/telemetry/invocations-YYYY-MM.jsonl` with its outcome:
`spawned`, `substituted`, `refused` or `launch_failed`. A refused attempt
has no session record, so only the invocation log counts it. Code:
`horch_core::telemetry::invocations`. Kept 400 days.
_Avoid_: spawn (for a refused attempt), launch

**Hook event**:
1 allowlisted lifecycle record that a harness hook or extension appends
through `horch hook record` into `<state root>/telemetry/hooks-YYYY-MM.jsonl`.
Code: `horch_core::telemetry::hooks`. Kept 400 days.
_Avoid_: OTel event, trace

**Journal**:
The per-day list of finished and in-flight work across every project on the
machine, built from the task ledger, session records, and hook events. 1 day
runs from local midnight to the next local midnight. Code:
`horch_core::telemetry::journal`.
_Avoid_: daily log, report

**Journal entry**:
1 fleet task (grouped under its run) or 1 operator session on 1 local
calendar day. Every attempt of 1 task is 1 entry. An entry that spans
midnight is on each local day where it was active.
_Avoid_: row, item

**Operator session**:
A harness session that horch did not spawn. The journal records it only
after the operator opts in with `horch hooks install`. Code:
`horch_core::harness::hooks` and `crates/horch/src/cmd/hooks.rs`.
_Avoid_: manual session, user session

**Manual override**:
A use value that the operator sets for 1 pool window with
`horch quota set <pool> --window <w> --used <v>` or the Set usage dialog of
the web page. It replaces the probe value until a newer probe reads the
pool, until its `--resets` time, or, with `--pin`, until
`horch quota clear`. Stored in `<state root>/telemetry/quota-overrides.json`
and merged by `horch_core::routing::quota_override::merge_overrides`.
Output marks it `(manual)`.
_Avoid_: quota edit, fake usage

**Forced state**:
A pool state (`ok`, `tight` or `exhausted`) that the operator sets with
`horch quota set <pool> --state <s>` or Mark exhausted on the web page. It
wins over every measured window. It is a manual override of the pool, not
of a window, and has the same hold rules.
_Avoid_: pool lock, block

**Quota history**:
The append-only log of each change of a pool window or state, from a probe
or a manual action, in `<state root>/telemetry/quota-history-YYYY-MM.jsonl`.
The Pools view draws its burn-down charts from it. Kept 400 days.
_Avoid_: quota log, usage history

## Run board

The run board shows 1 **Run**. An orchestrated session is a Run grouped under
its workspace. **Session** keeps its meaning of 1 worker's record.

**Run board**:
The read-only Runs view of the telemetry page and the data behind it from
`horch ledger facts`: 1 run in 3 modes (Check-in, Triage, Plan), a Verdict and
a Map view, and deep dives for a task, a file or folder, a chain and a fan-out
group.
_Avoid_: dashboard, orchestrated session

**Trail**:
The ordered files and task-ledger records of 1 task: ticket snapshot, claim,
progress notes, messages, questions and answers, finish steps, handoffs,
compactions, conflicts, changed files and `DONE` summary.
_Avoid_: history, transcript

**Wait reason**:
The recorded cause that a queued task is not running now: `held`,
`blocked_by`, `exclusive`, `shared_checkout`, `own_overlap`,
`worker_on_its_way`, `spawn_refused` or `no_worker_spawned`. The task ledger
stores it as spans that change only when the cause changes.
_Avoid_: blocked reason, idle reason

**Run state**:
The classification of an active run at 1 point in time: `working`,
`waiting_on_operator`, `waiting_on_orchestrator`, `waiting_on_capacity`,
`waiting_on_dependency` or `finished_but_not_closed`. A rule decides it from
the task ledger, and it names no person. The run board sums hours by state.
_Avoid_: run status, health

**Search record**:
1 task-ledger record of 1 real skill or teammate search: caller, time, kind,
source, number of query terms and the SHA-256 hash of the query, the ranked
result ids with scores, and which results the caller then loaded or spawned.
It never holds the query text.
_Avoid_: search log, query log

**Milestone**:
A labelled marker across the run board: an automatic run stage (run created,
queue burst, wave landed, run gate, PR opened, run closed) or a named
`MAP.md` milestone.

**Resource**:
A file or folder that a ticket names in `Own`.

**Contention**:
2 or more open tasks that need the same resource, which causes an `Own`
overlap wait or a landing conflict.

**Fan-out group**:
3 or more work tasks in the same queue column with the same first 2 title
words, persona and blockers, folded into 1 `G<n>` item on the run board.
_Avoid_: batch, swarm

**Finish tail**:
The part of a run's time to land on the base branch that follows the task
work: run gate, CI and the wait for the PR merge (or run gate and close wait
for a local-only run).

**PRD**:
A product requirements document: why the work is worth doing, for whom, and what
is out of scope. It holds no design. The `grill` skill writes it to
`ai_docs/plans/<slug>/prd.md` before its interview, or checks the one that the
operator brings. Work with a clear need, such as a defect, has none.
_Avoid_: requirements spec, product spec

**Brief**:
The file `ai_docs/plans/<slug>/brief.md` with the operator's idea, a link to the
PRD (or the reason that there is none) and the settled decisions. The spec writer
builds from it.
_Avoid_: PRD, spec

**Delivery milestone**:
A numbered outcome in a PRD that a user can see. Number 1 is the smallest product
that tests the idea. It has no status. A brief names the delivery milestone that
it covers, and a later one has its own slug, `<slug>-m<n>`. It is not a run board
**Milestone**.

**Stage line**:
The 6-stage indicator `brief · spec · tickets · build · PR · merged` (`closed`
for a local-only run) that shows where an idea is, from brief file to landed
change.
_Avoid_: pipeline, progress bar

**Parallel ratio**:
How many tasks run at the same time on average. In a run it is the sum of task
work time divided by elapsed time. In a static ticket map it is the task count
divided by the effective conflict-free rounds (`N / W_eff`), shown beside the
count that uses `Blocked by` edges only (`N / W_dep`). `1.00` is strictly
serial.

**False wait**:
Time or a task slot that a rule delays without a `Blocked by` edge: an `Own`
overlap, an exclusive `Parallel: no` task, a shared main checkout or a landing
conflict.

**Serial chain**:
A maximal chain of 3 or more tasks (or fan-out groups) whose consecutive
`Blocked by` links share an overlapping resource. It is evidence of a
god-file candidate.

**Hotspot**:
A resource that 3 or more tasks own or overlap in 1 map or across runs.

**God-file candidate**:
A file that `detect_god_files` shows from 3 sources: the map under check,
recent task-ledger runs and cached offline git history. It is evidence for the
judgement of the ticket-writer, the orchestrator and the operator. It is never
an automatic refusal, and `horch ledger add-map` never changes its exit code
for it.
_Avoid_: god file rule, banned file

**Break-down task**:
An early-wave refactor ticket with the field `**Breaks down:** <path>`. It owns
`<path>`, splits it or puts a contract in front of it, and lands before the
follow-up tasks of a shared-worktree group start.

**Shared-worktree group**:
2 to 4 tasks that serve 1 end and have pairwise disjoint `Own` sets
(`WorktreeMode::Group`). They work in 1 `.worktrees/G-<group>/` checkout with 1
Cargo `target/`. Each worker commits only its own files, through its own
temporary `GIT_INDEX_FILE`. The group lands once, at the group close.

**Group close**:
The 1-time `recheck`, `land`, `pr` and `cleanup` pass of a shared-worktree
group. It runs when the last remaining member finishes, or when the operator
runs `horch ledger group land`.

**Changelog fragment**:
A Markdown file `changelog.d/<kebab-slug>.md` with 1 operator-visible release
note. Parallel tasks add fragments and never edit `CHANGELOG.md`.
`scripts/release-prepare.sh` joins the fragments into it and removes them at
release.
_Avoid_: unreleased entry

## Skill graph

The skill graph is built from teammate files and skill files, so a teammate is
still the file in `teammates/` and a persona is the teammate a worker runs as.

**Skill graph**:
The graph of teammate-to-skill links, skill-to-skill links and the logic graph
of each skill, built from the roster and the skill catalog that horch loads.
Code: `horch_core::skill_graph`. Read it with `horch skills graph`,
`horch skills search`, `horch teammates search` and the Skill Graph view of
the telemetry page.
_Avoid_: skill map, dependency graph

**Link**:
1 directed edge of the skill graph, with an edge type, a class (`gating` or
`informational`) and a `when` condition. A **strong link** is `expects`,
`in_phase` or a matched `conditional` link. A **weak link** is `may_use` or
`body_ref`. A `blocks` link does not count as coverage.
_Avoid_: relation, dependency (alone)

**Logic graph**:
The triggers, scenes with steps (or topics), typed skill-to-skill links and
findings of 1 skill, in `skills/<skill-name>/graph/logic.yaml`.
_Avoid_: workflow file, skill manifest

**Step map**:
The compact form of 1 logic graph, with step ids and the reporting command,
that `horch skills read <id>` prints after `SKILL.md`. `--raw` leaves it out.
_Avoid_: checklist

**Trigger list**:
The lines "when this, load that" that `horch ledger claim` prints for the
persona of the worker, at most 12 lines and 1,600 bytes, with 1 line that
counts the omitted triggers.
_Avoid_: skill list

**Step report**:
1 row of `skill_steps` in the task ledger: a worker did, skipped or was
blocked on 1 step id of a skill. Written by `horch ledger step`. It does not
block `horch ledger finish`.
_Avoid_: step log

**Gap report**:
The ranked list of unlinked and weakly linked skills, stale or missing logic
graphs, findings of logic graphs and low measured use. Read it with
`horch skills graph gaps`.
_Avoid_: audit report

**Eligible teammate**:
An offered teammate that `horch teammates search` marks as able to take the
ticket: it has a strong link to a skill that matches the query, or its name
or `brief_description` matches 2 or more query words.
_Avoid_: candidate, match

**Related teammate**:
An offered teammate that `horch teammates search` scores above 0 only through
weak links, an unmatched `conditional` link or its persona text. It is near
the topic and is not eligible.

**Start together**:
The set of candidates that `horch teammates search` names to start in
parallel on 1 piece of work: eligible teammates that each score 0.6 or more
of the first eligible score, no 2 with the same gating skill links, at most
4. The orchestrator selects from it: it starts each candidate for which it
can name a part of the work, with 1 ticket for each part.
_Avoid_: team, squad

**Synonym group**:
Terms that search treats as the same word, in
`crates/horch-core/src/skill_graph/synonyms.yaml`. A query term also matches
the other terms of its group, at a discount.

**Golden query set**:
The committed queries and expected top hits that judge a ranking change, in
`crates/horch-core/tests/fixtures/skill_search/golden.tsv`.

**Confident match**:
A skill that `horch ledger claim` adds to `LOAD FIRST` without the ticket
naming it, because it leads the next hit by a relative margin.

**Findable**:
Said of a skill or a teammate that search returns for its own cues, as
`horch skills graph check` judges it: a skill for each of its depth-0
triggers, a teammate as eligible for its `brief_description`.

**Category**:
1 of the 16 fixed values that name the field of a skill, a teammate or a
task, such as `godot`, `web` or `general`. It never names the work kind,
which is `phase` or `**Kind:**`. Code: `skill_graph::Category`.
_Avoid_: domain, tag, area

**Book skill**:
A `book-*` skill that turns the method of 1 published book into steps and
checks in our own text. A teammate offers it only in `available_skills`,
and `code-standard`, our own skills and the project's rules win over it.
_Avoid_: book summary, reading skill

**Workflow**:
A multi-phase project for a fleet run, as the folder `workflows/wf-<name>/`:
`workflow.yaml` with the questions, the phases and the final steps, and
`guide.md` for people. `horch workflow plan` turns it into `MAP.md` and 1
ticket for each phase.
_Avoid_: playbook, pipeline, recipe

**Named workflow**:
A workflow that a person built as a graph: each node is 1 skill with its
teammate, and a link makes the next node wait for the report. It is 1 file in
`<data root>/workflows/`, and horch compiles it to a workflow in memory. Its id
never starts with `wf-`.
_Avoid_: custom workflow, user workflow

**Copy of a workflow**:
A named workflow that names a built-in workflow as its original (`fork_of`). A
node with a `phase` is that phase of the original: horch adds the rule, the
checks, the gate, the review, the loop and the hooks from its own files. The
command is `horch workflow fork`.
_Avoid_: fork (as a noun), template, clone

**Phase**:
1 step of a workflow with an id of 2 digits, a teammate, its inputs, its
output, its checks and the condition `when` it runs on the answers. `plan`
writes 1 ticket for it, with the field `Phase: <workflow id>/<phase id>`. It
is not the skill phase of a spawn (`horch spawn --phase`).
_Avoid_: stage, step (for this)

**Fan-out phase**:
A phase whose tickets are not known at plan time. `plan` writes 1 ticket with
the fields `Fan-out` (the map that a later phase writes) and `Team`, and
`horch ledger add-map <map> --into T-n` replaces that ticket with the tickets
of the map. It is not a context fan-out.
_Avoid_: parallel phase, placeholder phase

**Fire**:
1 real run of a workflow on a small fixture project, with
`scripts/live/workflow.sh <id>`. A plan, a dry run or a run with fake
harnesses is not a fire.
_Avoid_: smoke run, trial (for this)

**Hook**:
A check that runs before or after an action of a worker. The key `hooks` of a
teammate, a base, a workflow or a phase declares it, on 1 of 8 events. It is
not a Claude Code hook, which the harness runs by itself.
_Avoid_: callback, trigger

**Built-in hook**:
A hook that horch ships: `turn-gate`, `keep-landed-work`, `check-ran-tests`
and `rust-format`. A `use:` entry names it. A `run:` entry is a hook of your
own.
_Avoid_: default hook, plugin

**Code standard**:
The `code-standard` skill: the fleet's code rules and the order of
authority. The project's `AGENTS.md` and linters come first, then
`code-standard`, then the craft skills, then the books.
_Avoid_: style guide, coding rules

**Language rule** (short: rule):
1 Markdown file in a rule store: 1 sentence, the reason, a bad and a good
example, the language and the file globs it applies to. A lesson of the
`humanize-code` skill is the input, and a language rule is the stored form of
it. A rule with the language `all` is a general rule: it needs no `paths`, and
it reaches every teammate first. Code: `langrules::rule`.
_Avoid_: coding rule, lesson (for the stored file)

**Rule store**:
A folder of rule files with their evidence. There are 2: the user store
`~/.config/horch/rules/` and the project store `<project root>/.fleet/rules/`.
A project rule replaces a user rule with the same id.
_Avoid_: rule database, rule registry

**Mirror**:
The copies of the active rule files that horch writes to
`.claude/rules/horch/` of the project, where Claude Code loads them. It is
untracked output of horch. `horch rules sync --remove` deletes it.
_Avoid_: cache, rules folder

## DDD runs

**DDD run**:
A task ledger run that takes 1 `ddd/` workspace through the 10 DDD steps
(and Run 2 of step 07), landing artifacts on the run branch.

**DDD gate**:
An operator review stop in a DDD run (DDD Gate 1 after step 04
`strategize`, and DDD Gate 2 after step 07 `balance` Run 1) where the
orchestrator presents `ddd/review.html`, open decisions, and blocking
questions and waits for operator direction.
_Avoid_: gate (alone), finish step

**Context fan-out**:
Parallel execution of 1 task per bounded context within step 08
(`define`), step 09 (`code`), or step 10 (`contracts`), each writing only
its own partial context files, followed by 1 merge-and-validate task
blocked by all context tasks.

**Balance point**:
Step 07 (`ddd-balance`) after step 06 (`organise`), plus its non-staling
Run 2 final pass (`ddd balance final`) after step 10 (`contracts`), that
rates cross-context integrations using Khononov's balance rule and checks
final contracts and Slice 0 enforcement rules.

**Integration strength, distance, and volatility**:
The three dimensions of Khononov's balanced-coupling model used by the
balance point: strength (`intrusive`, `functional`, `model`, `contract`),
distance (`same-module`, `other-module`, `other-deployable`, `other-team`),
and volatility (`high`, `low`), evaluated via
`BALANCE = (STRENGTH XOR DISTANCE) OR NOT VOLATILITY`.
