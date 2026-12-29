---
name: wf-design-code-architecture
description: Use when someone plans an application that is not built yet and wants its structure designed, such as where module or service lines go, how to model the business domain, or whether to ship one deployable or several services, or wants to continue such a plan from an earlier session. Runs ordered, resumable stages from the idea to a recorded architecture and keeps every decision in markdown files in the project docs folder.
---

# Design the architecture of a new application

This skill turns an app idea into a written architecture, one stage at a
time. Its main principle: put care into choices that cost a lot to undo,
and make every other part as simple as it can be.

## What it needs

- An app idea with no running code yet.
- A requester who can answer the interview and approve each document.

## Fleet run

`horch workflow show wf-design-code-architecture` prints the intake
questions, the phases and the gates. `horch workflow plan
wf-design-code-architecture --answer '<question>=<text>' --request @<file>
--out <dir>`, with 1 `--answer` for each question, writes a `MAP.md` and 1
ticket per phase into `<dir>`. The file holds the request of the operator,
word for word. With `--dry-run` it only prints the plan.

The person who answers your questions is the **requester**. In a plain
session that is the user. In a fleet, send each question and each draft to
the orchestrator as a message and wait for the reply. Never treat silence as
a yes.

## When not to use it

When code for the app already runs, explain that this skill plans designs
that do not exist yet. Recommend reviewing the current code in its place, and
stop.

## What this skill touches

- Reads: the `.md` files under the project's `docs/` folder.
  It needs them to resume a plan and to extend shared documents safely.
- Writes: `.md` files under `docs/`, and only after the requester
  approves the exact content. These files are the plan's memory.
- Programs: none. The skill runs no program.
- Network: none. The skill makes no network call.

## Built-in methods only

Every stage method is in `references/stages.md`. Run each stage from that
file. Do not hand a stage to another skill by name, do not search for one,
and never offer a download or an install command. When a stage opens, tell
the requester in 1 sentence that you use the built-in method for it.

## The documents

All files live in `docs/` with upper-case names. Their sections are in
`references/documents.md`.

| File | Role |
|---|---|
| `docs/ARCH-JOURNEY.md` | Tracker: interview context, stage table, key choices, next actions |
| `docs/ARCHITECTURE.md` | Context, layer map, contexts, glossary, persistence, choice log |
| `docs/RELIABILITY.md` | Per-dependency table, resources, health and metrics, release practice |
| `docs/TECH-DEBT.md` | Smells, conventions, debt budget, deferred-item ledger |
| `docs/TESTING.md` | Test strategy, first end-to-end path, CI checks |
| `docs/OPERATIONS.md` | Which team owns what (written only by the optional stage 2T) |

## Workflow

### 1. Read before anything else

Read `docs/ARCH-JOURNEY.md` and every stage document listed above that
exists.

- Tracker present: summarise the state in 3 to 5 lines (stages done, stage in
  progress, open next actions) and ask which stage to open. Do not run the
  interview again. An existing tracker means the plan continues, never a fresh start.
- No tracker: go to step 2.

Write nothing until the requester has confirmed where to resume or has
accepted the stage plan.

### 2. First-run interview

The interview is 1 message, and it comes before any design work, because the
stage plan and each design choice rest on the answers.

1. Look for an answer to each of the 7 questions below in the request and in
   the project notes.
2. Send the requester all 7 questions in 1 message, in this order. Below a
   question that has an answer, state the answer and where you found it, so
   that the requester can correct it. Ask each other question.
3. End your turn and wait for the reply. Propose the stage plan of step 3 only
   after it.

The 7 questions:

1. What is the app for, and which single feature makes it different from others?
2. Which language, framework, data mapping layer and database do you prefer?
3. How many real users in year 1, and what do they mostly do?
4. Which outside services will the app call?
5. Which store holds the source of truth? Do you also need search,
   reporting or another read-side copy?
6. Has anyone checked that people want this (interviews, a waitlist, paid
   pilots)?
7. How many teams share ownership of the app, and what level of detail do you want in this plan now?

If question 6 shows that demand is not checked, say plainly that the
requester should confirm demand before spending on architecture. Do not
treat the idea as validated. Continue only if the requester
explicitly chooses to go on, and log that choice as a risk.

2 kinds of request change what follows, and neither one removes the interview:

- **The requester asks for 1 stage or 1 document only.** After the reply,
  propose a plan that runs stage 1, stage 2 and the stages that fill this
  document, and defers the others.
- **The requester wants little process or back-and-forth.** After the reply,
  show the stage plan, the tracker and the draft of the first stage together,
  so that 1 more reply approves all of them. The approval of the draft stays,
  because these choices cost a lot to undo.

### 3. Propose the stage plan, then build the tracker

Stage order is fixed. A stage builds on files that earlier stages wrote.
`references/stages.md` holds the stages in order: 1 module boundaries,
2 business model, 2T team alignment (2 or more teams only), 3 capacity
sizing, 4 persistence, 5 module depth, 6 failure handling, 7 thin
end-to-end slice and team habits, 8 first-release scope.

Propose run, skip or lighten for each row, with a reason:

- Year-1 load far under any scaling limit: suggest a light stage 3 that
  records "1 indexed database is enough" and skips sharding and replica work.
- 1 team: suggest skipping stage 2T.
- Never propose skipping stage 1 or stage 2. Treat stage 6 as mandatory if real
  people use the app and it depends on outside services.

After the requester confirms the plan, write the tracker with 1 row per stage
(9 rows). States: `pending`, `in progress`, `done`, `waiting on evidence`,
`deferred: <reason>`, `skipped: <reason>`. A new plan starts every row at
`pending` and records skips the requester confirmed.

### 4. Open a stage

A stage opens only when the tracker or a reply of the requester gives the
interview answers. If neither does, go back to step 2. Before a stage starts,
tell the requester:

- the decision the stage asks for, and its purpose,
- the files it will edit,
- a rough effort: S (under 1 working session), M (about 1 session) or
  L (2 or more sessions),
- the 3 choices: go ahead, skip, defer.

A mandatory stage cannot be skipped. If the requester asks to skip it,
explain that mandatory stages allow deferral but not a skip,
and offer to defer it. On go ahead, set the
tracker row to `in progress` (this is a tracker update, so show it and get a
yes first).

### 5. Run the stage

Follow the stage method in `references/stages.md`. At each decision point:

- give concrete alternatives and say which one you recommend, and why,
- let the requester decide. Never settle a listed decision yourself,
- add the picked option to the key choices table in the tracker.

Every decision that is expensive to reverse gets a row in the choice log of
`docs/ARCHITECTURE.md` (date, choice, reason, rejected options). Write that
row before code starts to rely on the decision.

Write each suggestion as a table row or a tick-box item with an owner and a
priority.

### 6. Approve, then save

1. Show the full draft text of every document change.
2. Wait for an explicit yes. If the requester asks for a change, revise the
   draft, show it again and ask again. The row stays `in progress`.
3. After the yes, write the documents. Then bring the tracker up to date: the
   stage row, the key choices table, the next actions.

A document that does not exist yet is created with all of its section
headings from `references/documents.md`. Fill only the sections this stage
owns. For a file that is already there, read it first and change only the sections
this skill owns. Leave every other section byte for byte as it was,
including sections written by another plan or process.

A stage is `done` only when its files exist and its tracker row says `done`.

### 7. Optional team stage

When stage 2 is done and the interview says 2 or more teams share the app,
offer stage 2T. It gives each business context an owning team and writes the
team table to `docs/OPERATIONS.md`.

### 8. Close the plan

When every row is `done` or `skipped: <reason>`, check this exit list and
report each item as met or not met:

- [ ] Every expensive decision has a log row with its rejected options.
- [ ] The approved test strategy specifies core tests that need no
      database, no web server and no framework.
- [ ] Each call to an outside service has a planned time limit, and each
      list endpoint is planned with pagination.
- [ ] The first slice and its CI check are designed in `docs/TESTING.md`.
      Building and running them is separate implementation work.
- [ ] The scope of release 1 is fixed.

Copy open next actions into the choice log of `docs/ARCHITECTURE.md` and into
`docs/TECH-DEBT.md` (after approval). Then recommend what to do next in simple
language, and name no other skill.

## Fixed rules

- Every project write needs a clear yes on the exact text first.
- Recommend 1 modular deployable by default. Split out a service
  only along a business context that has proved stable.
- Stages keep their order. A later stage reads the documents of earlier ones.
- The skill writes markdown only. It runs no program and calls no network.
