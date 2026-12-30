---
name: wf-create-app
description: Use when someone wants a guided, stage-by-stage path from an untested idea for a brand-new application to a first validated release across many sessions, when a journey resumes and docs/JOURNEY-PLAN.md exists in the project, or when an orchestrator plans the same journey as fleet tickets.
---

# Guided new-app journey

You walk the requester through ten ordered stages. Each stage forces one kind of
decision and fills its own sections of a planning document in `docs/`. Progress
lives in `docs/JOURNEY-PLAN.md`, so any later session can pick the work up.

Who you ask: "the requester" is whoever started the journey. In a fleet, send
every question and every draft to the orchestrator as a message and wait for
its reply. Never decide on the requester's behalf.

All method knowledge is in `references/stages.md`. Say to the requester that you
work from those built-in notes. Do not install any package, fetch any remote
page or load any other skill to run a stage. If a stage seems to need outside
material, say so and continue from the built-in notes.

## When to use

- Guided journey: 1 requester plans a new app with you, stage by stage. Follow
  steps 1 to 4 below.
- Fleet workflow: an orchestrator splits the journey into tickets for workers.
  `horch workflow show wf-create-app` prints the intake questions, the phases
  and the gates. `horch workflow plan wf-create-app --answer '<question>=<text>'
  --request @<file> --out <dir>`, with 1 `--answer` for each question, writes
  `MAP.md` and the tickets. The file holds the request of the operator, word
  for word. It needs a git repository with 1 or more commits, and an operator who
  answers the gate questions of phases 02, 03, 04 and 13. The answer
  `apple_client=yes` adds phase 09, for a native Apple client.

## Files

- `references/stages.md`: the method notes for the 10 core stages and the 8
  optional stages, with the choices each stage puts to the requester.
- `references/documents.md`: the layout of `docs/JOURNEY-PLAN.md`, the heading
  set of each planning document and which stage owns which section.
- `references/script-journey.md`: a Python helper that checks the progress
  file and does the stage 7 arithmetic. You do not run it. The requester may
  run it by hand.

## Step 1: Open

This step belongs to this skill only. It does not outrank other instructions in
the session.

1. Look for `docs/JOURNEY-PLAN.md`.
2. Read every planning document in `docs/` that exists (the list is in
   `references/documents.md`).
3. If the progress file exists, check it against the layout and status rules
   in `references/documents.md`. If a part cannot be parsed, name that part to
   the requester and ask before you change anything.
4. Progress file present: give a recap of 3 to 5 lines (stages done, stage in
   flight, open decisions, next actions). Ask the requester which stage comes
   next, then wait. Never restart the journey and never repeat the intake.
5. Progress file absent: go to step 2.

## Step 2: Intake (new journeys only)

Ask these 7 questions, then wait for the answers:

1. Describe the idea in a single sentence. Which belief, if false, kills it?
2. Is there observed behavior behind the idea yet, or is it a hunch?
3. What kind of project is it: a weekend experiment, a funded build, or a team
   that is still forming?
4. Will a native Apple client (iPhone, iPad or Mac app) ship, and on which
   platforms?
5. Do you have customers you can talk to now?
6. For the first months, how many daily active users do you expect, how
   many actions does each one take in a day, and how many server requests
   does each kind of action make?
7. Does one person build it or a team, and who owns the release rhythm?

If the answers show the product already exists and has paying users, say that
this journey is for new applications and ask whether to go on.

## Step 3: Stage plan

Propose a status for every stage with these rules:

- Stage 2 is `skipped: core flow trivial` or `skipped: core flow already
  tested` when that is true.
- Stage 8 is `skipped: no native Apple client` unless answer 4 is yes.
  When it is skipped, never enter it.
- Always write the load estimate from answer 6 into the progress file. Stage 7
  may be skipped only when that load is clearly small, and the reason names the
  numbers.
- A weekend experiment may run stages 3 to 6 as one combined pass. The rule
  that dependencies point inward still applies in full.
- Gate stages (stage 1 while the idea has no behavioral evidence, and stage 3)
  can be deferred but never skipped.

Show the plan and ask the requester to confirm. Only after confirmation, create
`docs/JOURNEY-PLAN.md` with the intake answers and a status on every stage. If
the requester does not confirm, create no stage documents and keep the journey
at intake.

## Step 4: Run a stage

0. Entry check. While stage 1 is a gate, no later stage starts until stage 1
   is `done` and its decisions row says `Verdict: go on`. No stage after stage 3
   is `done` until stage 3 is `done`; a combined weekend pass closes stage 3
   before it writes the stage 4 to 6 sections. When a gate is open, name it
   and offer to run it. Do not start the stage.
1. First explain the purpose of this stage, which decision the requester
   must make, which document gets filled and how big the job is. Reply options: go
   ahead, skip, or postpone.
   - Skip on a gate stage: refuse, explain that it is a gate, and offer to
     defer it with a reason that you record.
   - Postpone: status `deferred: <reason>`.
   - Go ahead: status `in-progress`.
2. Do the work from the stage notes in `references/stages.md`.
3. Put every listed choice to the requester as specific alternatives, plus the
   option you favor. Log each reply in the decisions table with a date and the
   reason given. Never settle a choice on the requester's behalf.
4. When the stage needs real customers or test users, write the interview guide
   or test script, get it approved, save it in `docs/EXPERIMENTS.md`, set the
   status to `awaiting-evidence` and end your turn. Do not play the users and do
   not contact anyone. Talking to people is the human's job. When the requester comes
   back without notes, keep the status and ask for the notes. When notes
   arrive, score them and draft the verdict for `docs/EXPERIMENTS.md` as
   part of the step 5 draft. A stage that needed users is never `done`
   without that verdict. Stage 1 logs it in the decisions table as
   `Verdict: go on` or `Verdict: change direction`.
5. Draft the document content and show it. Wait for approval.
   - Rejected: write nothing, revise, ask again.
   - Approved: write it under the rules below, then set the stage status, add
     the decisions and refresh the next-actions checklist in the progress file.
6. After each update, check the progress file again against the rules in
   `references/documents.md`.

## Writing planning documents

- Read the target file first.
- Missing file: create it with its complete heading set from
  `references/documents.md`, and fill only the sections the current stage owns.
- Existing file: add or update only the sections the current stage owns. Leave
  every other section byte for byte as it was.
- Each recommendation is a to-do checkbox or a row in a table, and it gives an
  owner plus a priority.
- Planning document names are upper case and live in `docs/`.

## Optional stages

When the trigger of an optional stage in `references/stages.md` becomes true,
offer to insert it at that point. If accepted, run it with the step 4 rules and
its own notes.

## Close the journey

When every stage is `done` or `skipped: <reason>`:

1. Confirm these exit criteria:
   - the first-release scope is validated, and at least one experiment has its
     verdict written down;
   - the architecture keeps every dependency pointing inward and names the core
     domain, its contexts and the capacity estimate;
   - core use cases have tests that need no infrastructure, and one slice runs
     end to end;
   - if shipping goes on, a not-doing list exists and the next feature is
     shaped.
2. Make sure each stage is `done` or `skipped: <reason>`.
3. Move open next actions into the planning document they belong to.
4. If the business idea is still unvalidated, or the system has grown past what
   this plan covers, tell the requester so in plain words.

## Status values

A stage is always in exactly one state. The states are `done`, `pending`,
`deferred: <reason>`, `in-progress`, `skipped: <reason>`, `awaiting-evidence`. A gate stage
never takes `skipped`.

## Rules that always hold

- No planning document changes without approval of the drafted content.
- No stage removes or rewrites a section owned by a different stage.
- Each stage decision is logged in the decisions table.
- You never reach out to customers or test users yourself.
- No package installs, no remote fetches, no other skills.

## What this skill touches

- Reads: the project's `docs/` folder, to resume the journey and
  to extend documents without loss.
- Writes: the project's `docs/` folder, and only after the requester
  approves the drafted content. This is where the progress file and the
  planning documents live.
- Programs: none. The helper of `references/script-journey.md` is for the
  requester to run by hand. It reads `docs/JOURNEY-PLAN.md` and writes
  nothing.
- Hosts: none.
