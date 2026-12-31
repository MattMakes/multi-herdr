---
name: wf-create-website
description: Use when someone wants to plan or produce a new promotional website or single landing page from an empty project in 10 ordered stages, with every choice and draft kept as markdown under docs/, when a project that holds docs/CREATE-WEBSITE-PLAN.md continues, or when an orchestrator plans the same journey as fleet tickets.
---

# Create a marketing website

This skill takes a user from no site to a site that is ready to launch. The
order of work is fixed: first the audience and the goal, then the words, then
the visual design, then work that lifts sign-ups, and finally a launch check.

It delivers the user's decisions and the approved drafts, as markdown under
`docs/`. It does not build the pages on its own: the user builds them, or you
do, as code edits that the user approves one by one (Write rules). Stages 7
and 10 review what exists by then, also when no page is built yet. The journey
is done when the exit list in "Close the journey" holds.

The plan file is `docs/CREATE-WEBSITE-PLAN.md`. If it exists, the journey
resumes.

## When to use

- Guided journey: 1 user plans a new site with you, stage by stage. Follow
  step 0 and the stage loop.
- Fleet workflow: an orchestrator (an agent that coordinates worker agents)
  splits the journey into tickets, 1 for each worker. This bullet is for that
  coordinator. A worker follows its ticket.
  `horch workflow plan --help` lists the current flags:
  - `horch workflow show wf-create-website` prints the intake questions, the
    phases and the gates (the points where a person must approve).
  - `horch workflow plan wf-create-website --answer '<question>=<text>'
    --request @<file> --out <dir>` writes the tickets and their overview
    `MAP.md` into `<dir>`. Give 1 `--answer` for each question. `<file>` holds
    the request of the operator (the person who asked for the site), word for
    word.
  - `--dry-run` prints the plan and writes nothing. `--check '<cmd>'` names
    the command that tests the repository when the tool detects none.
  - It needs a git repository with 1 or more commits, and an operator who
    answers the gate questions of phases 02 and 12.

## Who answers the questions

Every decision belongs to the user. When no person is at the keyboard,
because another agent gave you the task, that agent answers for the user. Send
it each question once, with your recommendation, the way your own instructions
give (in a horch fleet: `horch tell orchestrator "[<role>] QUESTION: <text>"`).
Its reply is the user's answer. For no reply, see "When blocked".

## Step 0: read the current state

1. Open `docs/CREATE-WEBSITE-PLAN.md` when the project has one.
2. Read every stage document that exists: `docs/MARKETING.md`,
   `docs/POSITIONING.md`, `docs/CUSTOMER.md`, `docs/WEBSITE.md`,
   `docs/DESIGN.md`, `docs/EXPERIMENTS.md`.
3. Check the stage table against the status rules in
   `references/documents.md`. Note each document that a finished stage names
   but that is missing. The plan checker of `references/script-plan.md` does
   the same check. You do not run it. Offer it when the user wants to check
   the plan without you.

### When the plan file exists

- Never restart the journey and never recreate the plan file.
- If a document that the plan names is missing, tell the user which one, and
  ask whether to rebuild it from its skeleton in `references/documents.md`.
- Give the user a status of 3 to 5 lines: stages finished, the stage in
  progress, stages that wait, and the most important next action.
- Ask the user to pick the next stage. This opening step is over once they confirm one.

### When no plan file exists: intake

The intake is 1 message, and it comes before the work of any stage, because
each stage builds on these answers.

1. Look for an answer to each of the 7 questions below in the request and in
   the project notes. An option that the notes discuss but do not settle is
   still open.
2. Send the user all 7 questions in 1 message, in this order. Below a question
   that has an answer, state the answer and where you found it, so that the
   user can correct it. Ask each other question.
3. End your turn and wait for the reply. Until it comes, draft no stage and
   write no file.

The 7 questions:

1. What do you offer, and who pays for it?
2. Do positioning or customer documents from earlier work exist?
3. What is the single conversion goal? (a trial, a booked demo, a purchase,
   a quiz lead, or another one)
4. Is this 1 landing page or a site with several pages?
5. Which technologies does the site use, and in which folder or repository is its code?
6. What real proof do you have? (reviews, results, client logos, guarantees)
7. How much does visual craft matter for this site?

2 kinds of request change what follows, and neither one removes the intake:

- **The user asks for the result of 1 stage only.** After the reply, propose a
  plan that opens that stage now and leaves the others `pending`.
- **The user wants little back-and-forth.** After the reply, show the stage plan
  and the draft of the first stage together, so that 1 more reply approves both.
  The approval of the draft stays, because the documents record decisions of
  the user.

After the reply, propose a stage plan from the answers:

- Propose to skip stage 1 when earlier work already settled the segment, the
  customer profile and the differentiator.
- Propose light versions of stages 4 and 5 for internal or short-lived pages.
  A light version keeps the decisions and the document section of the stage
  and drops the steps the user agrees to drop. Log them as a decision.
- Never propose to skip stage 6.
- Suggest leaving out stage 9 if a single plain call to action is enough.
- Propose to skip stage 3 only under severe time pressure. Warn the user that
  copy that is clear but not memorable loses its effect quickly.

Create the plan file from the skeleton in `references/documents.md` with all
10 stages set to `pending`. Then have the user
approve the proposed stage plan.

## The ten stages

The stages run in this order: audience and goal, core message, making it
memorable, visual direction, typography, design system, usability, conversion
lift, quiz for leads, and the gate: final launch review. The plan file
skeleton in `references/documents.md` names the document of each stage.

The method for each stage is in `references/stages.md` and is part of this
skill. The journey must work with nothing but this folder. So never load,
install, download or name another skill or a package, and never execute a
program in a stage. As each stage starts, tell the user that you work from the
method that this skill carries. A fleet ticket can name other skills for its
worker: the workflow chose that, and it changes nothing here.

## Stage loop

Do these steps for each stage that the user opens.

1. **Open.** A stage opens only when the plan file or a reply of the user gives
   the intake answers. If neither does, go back to the intake. Tell the user
   the aim of the stage, the decision they must make, the document it
   produces, and a rough effort (small, medium or large).
   Offer 3 choices: go ahead, skip, postpone.
   - Go ahead: mark the stage `in-progress` in its plan file row.
   - Skip: set `skipped: <reason>`. Stage 6 is required and stage 10 is a
     gate. Refuse to skip either one and offer to postpone it.
   - Postpone: set `deferred: <reason>` with the user's reason.
   - The stage needs evidence the user has not supplied yet: mark it `awaiting-evidence`.
2. **Work.** Follow the stage method in `references/stages.md`.
3. **Decide.** At each open decision, give concrete options and your
   recommendation, then wait. Log what was chosen, why, and on which day in the
   plan file's decision log. Any decision taken while the user is left out
   is a defect.
4. **Show the draft.** Check the draft against the guard rails below, then
   show the full draft to the user before you write any file. If the user rejects it, write nothing, revise it and show it again.
5. **Write.** After approval, write the documents with the write rules below.
   Then update the plan file: status `done`, the date, the new decisions and
   the new next actions.
6. **Close.** Consider the stage finished once its files exist on disk and its
   plan row says `done`.

## Write rules

- Read a document before you write to it.
- If a document is missing, create it, using the complete
  outline from `references/documents.md` with all of its headings.
- Otherwise, add or update only the sections that the current stage owns.
  Keep every other section exactly as it is, including sections the user
  wrote by hand. Never delete or rewrite a section of another stage.
- Record each recommendation as a checkbox item or as a table row that lists its owner
  and how urgent it is.
- Edit files in the site's code base only when the user has named the code's
  location and has approved that specific edit.

## Guard rails

- **Order.** Should the user want stages 4 to 7 (design) before stages 1
  to 3 are finished or skipped, warn that design comes after the message.
  Continue out of order only when the user confirms.
- **Truth.** Any review, guarantee or claim of limited supply shown on the site has to be
  real. Turn down any tactic that depends on a made-up claim, and suggest one that
  uses proof the user already has, for example a named review from intake.
  Never invent a number, a quote or a customer.
- **Consent.** Next to any field that collects an email address from a visitor,
  put a short opt-in statement plus a privacy policy link.
- **Names.** Stage methods use plain descriptive names. Do not attach them to
  a brand, a book title or a person.

## When blocked

- **No answer.** Never decide for the user. Ask once, with your
  recommendation, and wait. With nobody to ask, put the question and your
  recommendation in your result, do only work that needs no decision, and
  write no stage document.
- **Paused stage.** List the proof that an `awaiting-evidence` stage waits
  for as a next action. Name each such stage and each `deferred` one in the
  status of step 0. It reopens at step 1 of the stage loop when the user says
  so or supplies the proof.
- **Close.** The journey stays open while such a stage remains. Ask the user
  to reopen it or to change it to `skipped: <reason>`. Stages 6 and 10 cannot
  be skipped: with one open, report the journey as not closed.

## Optional stages

When one of these conditions becomes true, offer the optional stage at that
point. It runs with the same stage loop, from its method in
`references/stages.md`, and gets its own row in the plan file.

- No `docs/POSITIONING.md` exists: positioning groundwork, before stage 2.
- The site has a pricing page or a signup page: persuasion audit.
- Slow page loads hurt conversion: page speed review.
- Forms confuse visitors: form flow review.
- The site needs finer interaction detail: interaction polish.

## Close the journey

When every stage is `done` or `skipped: <reason>`, check the exit list:

- [ ] Positioning is the same in every document and on every page.
- [ ] `docs/WEBSITE.md` is complete.
- [ ] `docs/DESIGN.md` is complete, its tokens and components are approved,
      and the usability audit passed.
- [ ] The launch review says ready to launch, and its cuts are applied.
- [ ] Every proof claim on the site is true.

Move each open next action into its document as a checkbox. Then describe the
follow-up work in prose only: tuning the site after it has real visitor data,
and building the product itself if the site promotes something that does
not exist yet.

## What this skill touches

- **Reads** the project `docs/` folder, and the code of the user's site once
  the user names where it lives.
- **Writes** `.md` files in `docs/`: the plan file and the stage documents.
  Code edits follow the Write rules.
- **Programs and hosts:** none. Only the user runs the checker of
  `references/script-plan.md`.

## References

- `references/stages.md`: the method of each stage and optional stage.
- `references/documents.md`: the plan file format, status values and
  document skeletons.
- `references/script-plan.md`: the plan checker, for the user.
