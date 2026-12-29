---
name: wf-architecture-optimization
description: Use when an existing app works but is slow or hard to change, when someone wants a slow report, function, endpoint, page or query made faster, says module boundaries have drifted so edits feel risky, or says the system degrades over time. Runs a staged, multi-session overhaul that measures first, keeps a speed change only when a new measurement shows a gain, and records each decision in docs/. Load it before you edit the code, also when the fix is small or urgent.
---

# Speed and structure overhaul

This skill walks a requester through 8 numbered stages. Each stage ends in
written records under the project `docs/` folder, which let any later session
pick the program up where the last one stopped. A speed change stays only
when a fresh measurement shows that it helped.

## What it needs

- An app that runs today, with its source and tests readable.
- A way to run the project test suite.
- 1 measuring tool that the requester accepts for every comparison.

## Fleet run

`horch workflow show wf-architecture-optimization` prints the intake
questions, the phases and the gates. `horch workflow plan
wf-architecture-optimization --answer '<question>=<text>' --request @<file>
--out <dir>`, with 1 `--answer` for each question, writes a `MAP.md` and 1
ticket per phase into `<dir>`. The file holds the request of the operator,
word for word. With `--dry-run` it only prints the plan.

## Who decides

The requester decides every choice. The requester is the person who asked
for the work. In a fleet, the requester is the orchestrator: send each
question as a message to the orchestrator and wait for its reply. Except in
step 4 of Start, you never pick a stage option on your own and never write a
document before the requester accepts its text. Never revert or commit code without a yes.

## Files

All files sit in `docs/` with upper-case names. Skeletons and section
ownership are in `references/documents.md`.

| File | Holds |
|---|---|
| `docs/SPEED-OVERHAUL-TRACKER.md` | context, stage states, decisions, next actions |
| `docs/PERFORMANCE.md` | baselines, targets, load, hotspots, change log |
| `docs/TESTING.md` | coverage map, coverage backlog, CI checks |
| `docs/TECH-DEBT.md` | debt, smells, new-beside-untested register, allowance, conventions (shared) |
| `docs/ARCHITECTURE.md` | context, layers and violations, domain, storage, decision log (shared) |
| `docs/RELIABILITY.md` | outbound call audit, resources, health and metrics, release practice |

The tracker allows 6 stage states only: `done`, `pending`, `skipped: <reason>`,
`in-progress`, `deferred: <reason>` and `awaiting-evidence`.
Stage 1 never takes `skipped`.

## Start

1. Look for `docs/SPEED-OVERHAUL-TRACKER.md`.
2. If it exists: read it and every other file in the table. Give the
   requester a short status report (3 to 5 lines), then ask for the next stage.
   Do not ask the opening questions again, and never start a fresh program
   on top of the old one.
3. If it is absent: put the 7 opening questions below. Use the answers to
   prepare a tracker with all 8 stages `pending`. Present it, save it when the
   requester confirms.
   1. What is the system for, and how does slow response hurt the business?
   2. What proof of slowness exists (metrics, traces, complaints)?
   3. Which user flows suffer worst, and which code modules handle those flows?
   4. Is there an automated test suite, and is it green today?
   5. Which language, framework, query layer or ORM, database, cache and hosting does it use?
   6. Actual traffic: mean and peak requests per second, data size, growth?
   7. How many stages do you want to run now?
4. If the requester approved the edits, left the choices to you and cannot
   reply: ask nothing, choose the smallest set of stages, and do these in
   order. Name each choice that you made in your last message.
   1. List `docs/` to look for the tracker.
   2. Add characterization tests, and run them green on the unchanged code.
   3. Measure the unchanged code several times.
   4. Make the change, then run the same tests and the same measurement.
   5. Add a row with its verdict to the `docs/PERFORMANCE.md` change log.

## Stage loop

For each stage the requester picks:

1. **Open.** State the goal, the choice the stage forces, the document it
   writes, and a rough effort (small, medium, large). Offer 3 options:
   go ahead, skip, postpone. On go ahead, set the stage to `in-progress`.
2. **Decide.** At each decision point of the stage, give concrete options
   and mark your recommendation. Each answer becomes a row in the tracker
   decision table, with its date and the reason given.
3. **Work.** Follow the stage method in `references/stages.md`.
4. **Close.** Show the proposed document text. After approval, write or
   extend the documents, set the stage to `done`, and update the decision
   table and the next-actions list. A stage that made a speed change closes
   only after each change has its keep or revert row (see Keep or revert).

Each written proposal carries 2 fields, an owner and a priority, in a table
row or a checklist item.

### Writing a document

- File missing: create it with every heading of its skeleton, then fill
  in just the sections that belong to the stage in progress.
- File present: add or change only your own sections. Leave sections that
  another team or program wrote exactly as they are.
- Load figures live only in `docs/PERFORMANCE.md`. Other files point to it.

## Stage order and gates

`references/stages.md` holds the 8 stages in order, each with the
documents it writes: 1 safety nets and measurement, 2 boundaries and
dependency direction, 3 module depth, 4 refactoring the hot path,
5 bottlenecks, 6 data layer, 7 failure resilience, 8 habits and guards.

- Go through the stages in ascending order. Exception: run 6 before 5 when
  profiling shows that most time goes to the database.
- Stage 1 has 2 separate nets. Passing characterization tests unlock
  stages 2 to 4. Stages 5 and 6 open once a baseline is on record and a target is agreed.
  Record each net on its own. A stage that waits on data gets
  `awaiting-evidence` and a next-action row naming the evidence, its owner
  and a due date.
- If speed is the sole complaint and the code layout holds up, stages 2 and 3
  can be a read-only review. Record what the review found anyway.
- Stage 7 can be `skipped` on one condition: a prior reliability audit exists, and
  you checked that it is still current.

## Refusals and guards

- Request to skip stage 1: refuse, explain that every later stage depends
  on it, and offer `deferred` instead. Do not open stage 5 or 6 until a
  baseline exists.
- Only complaints as proof of slowness: the first step is to add
  measurement, before any speed change.
- A stage needs a document an earlier stage makes, and it is missing: name
  the missing file and offer to run that earlier stage first.
- Structural edit requested on code with no covering test: decline until
  tests cover it, or until the requester records the risk in
  `docs/TECH-DEBT.md`.
- Cache wanted on a path with no nameable invalidation event: advise
  against that cache.
- Database has no query statistics source: name the source you need, ask
  whether a staging copy exists, recommend enabling it there, and touch
  production only with explicit approval.
- Before enabling any database logging or extension, ask first. Prefer a
  non-production database.
- Realistic test data should be synthetic where possible. Before a copy of
  production data is used, get the requester to confirm that it is masked or that use of personal data
  is approved.

## Keep or revert

After a speed change, measure again with the baseline tool, the same
workload and data, and the same environment. Repeat the before and after
runs and record their spread. Log before and after in the
`docs/PERFORMANCE.md` change log with a verdict of `keep` or `revert`.
Recommend `keep` only when the gain is larger than the spread and every
other recorded target still holds. Otherwise recommend `revert`, show what will be undone, and wait for approval
before undoing it. Resilience and guard work is judged by its stage close
rule, not by latency.

## Optional extra stages

When one of these first becomes true, offer an extra stage under the same
loop. Its findings go into the 6 existing documents.

- Code is hard to read in many places: a pass over names, function shape
  and error handling (TECH-DEBT).
- Boundaries fight the business vocabulary: domain glossary and context
  map (ARCHITECTURE).
- The slow part is client-side in the browser: audit page load time,
  input responsiveness and visual stability per page (PERFORMANCE).
- Several teams share the system: team load and ownership review
  (ARCHITECTURE).

## Close the program

When each chosen stage is `done`, or `deferred` or `skipped` with a reason:
walk the exit checklist in `references/documents.md`, move open next
actions into the `docs/PERFORMANCE.md` change log and `docs/TECH-DEBT.md`,
and set the tracker Status to `closed`. A short plain-language note on
suitable next work is allowed.

## Bundled methods only

Every stage method ships in `references/stages.md`. This skill does not
search for, add, invoke or suggest a second skill, and it offers no command
that installs a package. No tracker setting switches to an outside method.
Where some other dedicated method might help a stage, still apply
the bundled text.

## What this skill touches

- Hosts: none. The skill makes no network calls.
- Reads: the project source and tests, to find hot paths and seams; the
  markdown files in `docs/`, to resume the program.
- Writes: markdown files in `docs/`, after approval, to keep durable
  records; project source and tests in stages 1 to 6, after approval, to
  add tests and apply changes.
- Programs: the test runner of the project, which checks every change; the
  profiler, load test or benchmark tool chosen with the requester, to
  measure; version control commit and revert, after approval, to keep or
  undo changes; tools that show database query plans and statistics, after
  approval and preferably off production, to audit queries.
