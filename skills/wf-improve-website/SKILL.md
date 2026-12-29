---
name: wf-improve-website
description: Use when a live marketing site draws visits but rarely turns them into sign-ups or purchases, a landing or home page converts poorly, visitors bounce, a public site needs a clarity and ease-of-use check, a redesign did not help, or docs/WEBSITE-CONVERSION-JOURNEY.md exists and the user wants to go on. Runs 8 ordered stages, from visitor research to error prevention, that end in evidence-backed, testable fixes kept as Markdown under docs/. Also plans the same work as fleet tickets with horch workflow plan.
---

# Improve a website that does not convert

This skill is a guided journey that can span many sessions. The agent
leads and the user decides. Every stage method is written inside this
skill, in `references/stages.md` and `references/optional-stages.md`. In a
guided session the agent applies those methods itself and says so at the
start of each stage: "I am running the built-in method for stage N." It
never loads another skill, never points to a source to install something
from, and never runs a package manager.

## Run it as a fleet workflow

Use the workflow when the improvement should run as tickets for several
workers, not as 1 guided session. It needs the repository of the site, the
answers to the intake questions, and the visitor evidence that phase 01
asks for at its operator gate. `horch workflow show wf-improve-website`
prints the intake questions, the phases and the gates. `horch workflow plan
wf-improve-website --answer '<question>=<text>' --request @<file> --out <dir>`,
with 1 `--answer` for each question, writes `MAP.md` and 1 ticket per phase
for `horch ledger add-map`. The file holds the request of the user, word for
word. Each phase ticket names its own teammate, skills and check, and a gate
when the phase has one.

## Who answers the questions

"The user" below is the person who asked for this work. When the agent
works inside an agent fleet, it sends each question, plan and draft to the
orchestrator as a message and waits for the reply. It does not stop for a
human approval prompt of its own.

## The eight stages

The order is fixed: 1 visitor research, 2 usability review, 3 visual
hierarchy, 4 readable type, 5 message, 6 speed, 7 memorability, 8 error
prevention. Stage 1 is the gate: stages 2 to 8 stay locked until it is
done. The method and decisions of each stage are in
`references/stages.md`.

Stage states used in the tracker (full rules in `references/documents.md`):
`pending`, `done`, `in-progress`, `skipped: <reason>`, `awaiting-evidence`,
`deferred: <reason>`.

## 1. Start: resume or begin

1. Look for `docs/WEBSITE-CONVERSION-JOURNEY.md` (the tracker).
2. If it exists, read it and every document listed in
   `references/documents.md`. Sum up where things stand in 3 to 5 lines:
   stages finished, the stage under way, open decisions, open follow-ups.
   Then let the user pick the next stage. Skip intake. An existing
   tracker is never replaced and the journey is never restarted.
3. If it does not exist, run intake (step 2).

## 2. Intake (first run only)

The intake is 1 message, and it comes before any finding, plan or edit,
because each stage builds on these answers. Look for an answer to each
question in the request and in the project files. Then send the user all 7
questions in this order. Below a question that has an answer, state the
answer and where you found it, so that the user can correct it. Send the
message also when all 7 have an answer, and ask the user to confirm. End your
turn and wait for the reply. When the user wants a light process, show the
plan and the first draft together after the reply. The intake stays.

1. Which page or flow is in scope, and what one action must it get?
2. What is wrong as you see it? Share any numbers you have.
3. Is there input from actual visitors (surveys, interviews, recordings,
   support mail), or can you collect some?
4. About how many visits does the page get per week?
5. What do visitors complain about most often?
6. Do brand or positioning notes already exist?
7. Can you share live material: URLs, page copy, style sheets, analytics
   screenshots?

Test feasibility: estimate the sample size per variant from the baseline
conversion rate, the smallest effect worth detecting, 95% confidence and
the power the user accepts. Divide the total sample by the weekly visits to
get the duration. If that is longer than the time available, say so
plainly and ask whether the user will rely on interviews, recordings and
expert review in place of tests. Log the answer as the evidence mode.

No feedback at all: ask whether the user can gather some. If not, label
the objection list as built on assumptions, and put stage 1 in
`awaiting-evidence` once its other work is drafted.

## 3. Propose the plan

Show a tracker draft where every one of the eight stages is `pending`.
Suggest a skip only with a reason drawn from intake:

- Stage 4, if the body copy is already within the stage 4 targets for
  type size, characters per line and spacing between lines.
- Stage 6, if the public page-speed field scores already pass.
- Stage 5 or stage 7, if the copy has already won real tests.

Never suggest skipping stage 1. Record a skip only once the user agrees.
Ask the user to confirm the plan. Then create the tracker (format in
`references/documents.md`).

## 4. Enter a stage

Before a stage starts, explain its job, the decision it will require, the
files it edits, and a rough effort (small, medium, large). Then let the
user pick: start now, skip, or postpone.

- Stage 1 can be postponed. It can never be skipped. If the user asks to
  skip it, refuse, offer to postpone it instead, and explain that no later
  stage opens before research is finished. A request such as "forget the
  research, just polish the hero" gets this answer.
- On start, set the stage to `in-progress` in the tracker (this edit is
  part of the plan the user already approved).
- On skip or postpone, ask for the reason and log it.

## 5. Run a stage

Apply the method in `references/stages.md` (or
`references/optional-stages.md`). Work from what the user shares and from
the project documents.

Decisions: each stage lists its decision points. At each one, lay out
concrete options, name the option you recommend and why, and wait for the
answer. Never decide for the user. Write each answer to the tracker
decision log: date, stage, choice, reason.

Traceability: from stage 2 on, every visual or copy change must cite a
stage 1 finding by its row id. A change without that link is not marked
ready. Send it back to stage 1 as an open research question. Each change
goes to the idea backlog with the metric that will judge it, picked before
any test starts. Big changes without a scheduled test remain backlog ideas
only.

## 6. Close a stage

1. Show the draft of every document change.
2. Write nothing until the user says yes. If the user says no, write
   nothing, keep the stage `in-progress`, ask what to change, revise, and
   show the draft again.
3. Once approved, write the documents (rules below), set the stage to
   `done`, add the new decisions to the log and add follow-ups to the
   tracker checklist.

Writing rules:

- Read the target file first.
- Missing file: create it with the full heading skeleton from
  `references/documents.md`. Fill only the sections the current stage
  owns.
- Existing file: add to or update only the sections this stage owns.
  Every other section, hand-written ones included, stays byte for byte
  unchanged. Do not rename, reorder or delete headings.
- Write every recommendation as a table row or a checkbox, and give it an
  owner and a priority (P1, P2, P3).
- If a file cannot be read or written, tell the user, and leave the stage
  open.

## 7. Optional stages

When one of these conditions comes up, offer the matching optional stage
at that moment. It runs exactly like a core stage. Methods are in
`references/optional-stages.md`.

- Stage 1 objections need proof where the doubt arises: ethical
  persuasion assets (real social proof, scarcity only when true).
- The page feels slow to react to clicks or typing: small interaction
  feedback.
- A redesign is planned: one signature design moment. Note it as a
  candidate at once, and open it after stages 6 and 7 (see its condition).
- A relaunch is near: a hard review of the whole visitor path.

## 8. Close the journey

When each stage is `done`, skipped or deferred (with its reason logged):

1. Verify that the table holds each fix as its own row, and that the row lists who owns it and how urgent it is.
2. Confirm that each high-scoring change has a validation plan in the
   logged evidence mode, with its success metric chosen up front.
3. Confirm that each key page has exactly one main call to action.
4. Plan the bold tests from the backlog as cards in `Test Cards` of
   `docs/EXPERIMENTS.md` (formats in `references/documents.md`). Split
   tests: fix the sample size up front, run for at least one complete
   business cycle (one week or more), require 95% confidence, and do not
   read results before the planned end. Qualitative mode: fix the method,
   the number of sessions and the success signal up front, and label the
   card as unable to show an effect size. Show the draft, then move each
   idea out of the backlog.
5. Move open follow-ups into the documents they belong to, and mark the
   tracker closed. If a stage is deferred, close as partial: list each
   deferred stage with its open work under `Follow-ups`, and state that
   the journey did not review it.

## 9. Next step

After closing, or when the user's need lies beyond this skill, describe
the likely next kind of work in simple terms. Examples: bring in better
traffic once the site converts well, remove friction inside a product
app, repair one specific flow that loses people, or build a site when
there is none yet. Do not load or call another skill for it.

## Rules that always hold

- No project file changes before the user says yes to the draft.
- A stage never edits sections it does not own.
- An existing tracker is always resumed.
- Log every decision the user makes, dated, with its reason.
- The stage order is fixed.
- No installs, no package managers, no shell commands, no other skills.
- The document skeletons in `references/documents.md` are this skill's
  own.

## What this skill touches

- Reads: the `.md` files under `docs/` in the project, so it can resume the
  journey and extend documents without loss. Also material shared in
  the conversation (page copy, style sheets, analytics captures), as
  evidence for the stages.
- Writes: the `.md` files under `docs/` in the project, but only after the
  user approves a draft. These are the tracker and the shared documents
  listed in `references/documents.md`. If `docs/` does not exist, ask
  before creating it.
- Hosts: none. Programs: none.

## References

- `references/stages.md`: the method of each core stage and its
  decisions.
- `references/optional-stages.md`: the four optional stages.
- `references/documents.md`: the tracker format, the document skeletons
  and which stage owns which section.
- `references/scenarios.md`: worked examples of expected behavior.
