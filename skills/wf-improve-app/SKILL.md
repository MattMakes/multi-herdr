---
name: wf-improve-app
description: Use when a shipped app is awkward to use, when its users complain, get stuck or give up in a screen or flow, when someone asks what is wrong with its experience and what to fix first, when in-product copy or paywalls need review, or when docs/APP-EXPERIENCE-JOURNEY.md exists and the owner wants to continue. Improves the user experience, not the code, through an ordered, approval-driven journey (customer goal, friction, mistakes, visuals, feedback, copy, honest upsell, speed, critique) kept as Markdown under docs/ so a later session can resume. A short path gives 1 audit or 1 list of fixes in few messages. Also plans the same work as fleet tickets with horch workflow plan.
---

# Improve a shipped app

This skill improves the experience of an app that already runs and has users. It does not change code. The fleet workflow also builds the fixes and the new text in the code, in phases 05 and 06. It produces decisions and ranked fixes, and it stores every result as Markdown under the project's `docs/` folder, so the next session picks up where this one stopped.

- Plan file: `docs/APP-EXPERIENCE-JOURNEY.md`
- Stage methods, intake questions and skip rules: `references/app-journey.md`
- Plan layout, stage states and shared document skeletons: `references/documents.md`
- Optional stages: `references/optional-stages.md`
- Fleet workflow: `horch workflow show wf-improve-app`

## Run it as a fleet workflow

Use the workflow when the improvement should run as tickets for several workers, not as 1 guided session. It needs the repository of the app, the owner's answers to the intake questions, and the user evidence that phase 01 asks for at its operator gate. `horch workflow show wf-improve-app` prints the intake questions, the phases and the gates. `horch workflow plan wf-improve-app --answer '<question>=<text>' --request @<file> --out <dir>`, with 1 `--answer` for each question, writes `MAP.md` and 1 ticket per phase for `horch ledger add-map`. The file holds the request of the owner, word for word. Each phase ticket names its own teammate, skills and check, and a gate when the phase has one.

## Who the owner is

The owner is the person who asked for the journey. When this skill runs as a worker in an agent fleet, the owner is the orchestrator: send each question and each draft to it as a message and wait for its reply. Never treat silence as a yes.

## What this skill touches

- Reads: Markdown under `docs/`, to resume the plan and to merge into shared documents. Also any material the owner shares (screens, copy, tickets, reviews, analytics or speed captures), because the audits need evidence.
- Writes: Markdown under `docs/`, once the owner has said yes to the shown draft. These are the plan file and the shared documents listed in `references/documents.md`.
- Hosts: none. The skill fetches nothing.
- Programs: none. The skill runs no shell command, no package manager and no installer.

It reads and writes nothing outside the docs folder.

## Built-in methods only

In a guided session, every stage, core or optional, runs from the method summary in this skill's `references/` files. The fleet workflow is different: each phase ticket names its own skills. When a stage starts, tell the owner plainly that you are working from the built-in method for that stage. Do not name a remote source for a method, do not suggest an install command, and do not hand a stage to another skill. When the journey ends, you may suggest, in simple terms, a type of follow-on work, but you do not start it.

## Workflow

### 1. Start or resume

1. Check that the docs folder exists. If it does not, ask the owner before you create it.
2. Look for the plan file. Read it and every shared document the journey writes to.
3. Plan exists: sum up where things stand in 3-5 lines (stages done, the stage in progress, open decisions, the next pending stage). Ask which stage to enter. Never run intake again and never replace the plan.
4. No plan: run intake (step 2).

### 2. Intake (first session only)

The intake is 1 message, and it comes before any audit or list of fixes. The ranking of the fixes depends on the answers.

1. Read the 7 intake questions at the top of `references/app-journey.md`. Look for an answer to each one in the request, in `docs/` and in the material the owner named.
2. Send the owner all 7 questions in 1 message, in their order. Below a question that has an answer, state the answer and where you found it, so that the owner can correct it. Ask each other question. When the material answers all 7, still send the message and ask the owner to confirm the answers: they are your reading until then.
3. End your turn and wait for the reply. Until it comes, write no file.
4. Follow up only on gaps. Record the answers as the plan's context section.

2 kinds of request change what follows, and neither one removes the intake:

- **The owner asks for 1 result only**, such as an audit or a list of fixes. After the reply, propose a plan that runs stage 1 and the stages that give this result, and defers the others.
- **The owner wants little back-and-forth.** After the reply, show the plan and the stage 1 draft together, so that 1 more reply approves both. The approval of each draft stays, because the documents record decisions of the owner.

### 3. Propose the plan

1. List the 9 core stages in their fixed order, each marked `pending`.
2. Suggest skips where the intake answers show a stage has nothing to gain, using the skip rules in `references/app-journey.md`. Give a reason for each suggested skip. Never suggest skipping stage 1.
3. Suggest any optional stage whose condition is already true.
4. Show the plan as a draft. Save the plan file once the owner says it is right. Record a skip only when the owner has agreed to it.

### 4. Enter a stage

1. A stage opens only when the plan or a reply of the owner gives the intake answers. If neither does, go back to step 2. Stage 1 is the gate. While it is not `done`, stages 2 and later are locked. If the owner asks for a later stage, explain that the later stages build on stage 1 findings, then offer to run stage 1 now or defer it.
2. Announce the stage: what it does, the choice it will force, the documents it changes, and a rough effort (small, medium or large). Offer 3 paths: go ahead, skip, or defer. For stage 1 a deferral is allowed and a skip is not. If asked to skip it, refuse and offer a deferral.
3. On proceed, set the stage to `in-progress` in the plan. This status change is part of the confirmed plan, so it needs no extra draft.

### 5. Do the stage work

1. Say that you use the built-in method, then apply the method from `references/app-journey.md`.
2. Ask the owner for the evidence the stage needs. If it is missing and cannot be gathered now, set the stage to `awaiting-evidence` and say what would unblock it.
3. At each decision point that the method lists, ask the owner. Give concrete options, say which one you recommend and why, and wait. Do not choose for the owner.
4. Add each answer as a row of the plan's `## Decision Log`: date, stage, decision, reason.

### 6. Trace every change to evidence

Each suggested interface or text change must point to evidence that stage 1, 2 or 3 found. A change that cites none goes back to those stages, and you do not list it as a fix. Each change that should ship gets a row in `## Experiment Backlog`, and its success metric is picked before it ships.

### 7. Save the stage

1. Build the draft: the exact sections and rows you will add or change in each document, and the plan update.
2. Show the draft and wait for approval. If the owner declines or asks for changes, write nothing, keep the stage `in-progress`, revise the draft and ask again.
3. After approval, write by the merge rules below. Then update the plan: stage set to `done` with the date, decisions added to the log, follow-ups added as checkboxes.
4. If a file cannot be read or written, tell the owner what failed and leave the stage as it was. Do not mark it `done`.

### 8. Merge rules for shared documents

- Read the file right before you write it, even if you read it earlier in the session. Another journey may have changed it.
- Missing file: create it with its full skeleton from `references/documents.md`, then fill only the sections this stage owns.
- Existing file: add to or update only the sections this stage owns. Leave every other section exactly as it is. Never remove, rename or reorder a section, even one this skill does not know. If an owned heading is missing, append it at the end of the file.
- A stage edits only rows it created. To change a row that another stage or journey wrote, add a new row that names the old one, and let the owner decide what happens to the old row.
- Record each recommendation as a table row or a checkbox line. Each one names an owner and a priority.

### 9. Close the journey

Close when every core stage is `done`, or skipped or deferred with a reason.

1. Check that each shared document holds what its stages promised (see the closing checks in `references/app-journey.md`).
2. Carry each open follow-up into the document whose section owns it.
3. Mark the plan closed with the date.
4. You may then name in plain words a sensible next focus from the options in `references/app-journey.md`. Do not load or start anything to pursue it.

## Rules that hold in every stage

1. Core stages keep their set sequence, except where the owner skips or defers one.
2. Nothing on disk changes until the owner has said yes to the draft that shows the change.
3. Sections written by other journeys or by hand stay untouched.
4. Every owner choice is logged with date, stage and reason.
5. Each saved recommendation names an owner and a priority.
6. Each change that goes live has a row in `docs/EXPERIMENTS.md`, and its success metric is chosen in advance.
7. Every persuasion claim (scarcity, urgency, popularity, testimonial) is true when it is recorded. A claim that cannot be confirmed is marked to cut or to replace with one that real evidence supports.
8. No fetch, no install, no shell, no other skill.

## Examples

- First session, empty docs folder, "adding a recipe is a pain, users tell us": ask the 7 intake questions, propose all 9 stages with skip suggestions, write `docs/APP-EXPERIENCE-JOURNEY.md` only after the owner confirms.
- Resume, plan shows stages 1 and 2 `done` and 3 `in-progress`: read every journey document, recap in 3 to 5 lines, ask which stage to enter. No intake.
- "Forget the goal work, jump to the visuals": decline, explain the lock, offer stage 1 now or a deferral.
- Stage 2 finds 4 problems on a checkout form, and `docs/DESIGN.md` already has a typography section from another journey: after approval, add 4 audit rows rated 0 to 4, and add 4 backlog entries that each carry an impact, a confidence and an ease score. The typography section stays as it was.
- A paywall says only 3 seats are left, but seats have no limit: mark the claim false. Ask the owner to choose between removing it and making it real. Suggest a truthful line, for example a launch price that ends on a real date.
- Stage 5 starts: say you use the built-in method, run the 4-part interaction audit, and offer no install and no fetch.
- The owner replies to a stage draft with "not yet, change the priorities": save no file, leave the stage marked `in-progress`, rework the draft and show it again.
- Native iOS only app that feels instant: propose stage 8 as `skipped: no web surface, native speed reported as instant`, and propose the optional iOS interface stage.
