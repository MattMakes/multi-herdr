---
name: grill
description: Use when the operator brings an idea, a document, a PRD or a spec to build from, asks you to write a PRD, wants the next milestone of one, or asks to be grilled. Writes a short PRD first when the need is not clear yet, then interviews the operator one decision at a time, each with a recommended answer, and writes the run's brief file.
---

# Grill

Reach a shared design with the operator before anyone writes a spec. You
frame the product in a PRD. Then you ask, and the operator decides.

| File in `ai_docs/plans/<slug>/` | Holds |
|---|---|
| `prd.md` | why: problem, users, proof, scope |
| `brief.md` | the settled decisions, with a link to the PRD |

The spec writer builds from both files and does not reopen them.
Always use the `ai_docs/plans/` of the main checkout, also from a worktree. Each
path of a PRD, brief or input that you hand over follows the
[path rule](references/templates.md).

Take the first row that fits. An earlier brief sets its own path (below).
When the operator asks for a PRD, write it also for small work, a clear need
or an older brief. When this idea has a PRD, never write a second one: check
it and report its path.

| Input | PRD | Interview |
|---|---|---|
| Nothing | ask for the idea in 1 or 2 sentences, or for a file path | then pick again |
| A request for only a PRD, or only a check of one | write it, or check the one that exists | only its open questions |
| Work that fits 1 ticket | no | no: queue 1 ledger task that links its PRD, if any (path rule) |
| A PRD, or a later milestone of one | no second one: check it | yes |
| Larger work with a clear need: a defect, or a refactor or migration with fixed limits | no: write `None - <reason>` under PRD in the brief | yes |
| An idea, or a document that is not a PRD | write it (section 2) | yes |

**Look for earlier files** in `ai_docs/plans/*/` before you write. `<slug>`
is the slug of the run, or the feature name in kebab-case. 1 folder holds 1
idea.

- Files of another idea: leave them. Use a new folder with the feature name.
- A `prd.md` with the status line of this skill is yours, not the operator's.
  Continue it and never write over it. When you change a `CONFIRMED` one, set
  it to `DRAFT`.
- A `brief.md` of this idea and milestone: read it and continue it, on the
  path that its PRD section names. Keep each decision and ask only what is
  open. When it has no PRD section and nobody asks for a PRD, add
  `None - older brief`. When its spec exists, ask first if the operator wants
  to change it.
- A PRD that exists: read [the milestone rules](references/milestones.md)
  before you choose the folder. They pick the milestone, keep the decisions of
  its earlier briefs and give a later brief the slug `<slug>-m<n>`.

## 1. Decisions, not facts

Ask only what the operator alone knows: intent, scope, priorities, taste, and
trade-offs they have to own.

How the code works today is a fact. Find it yourself and record it. Do a
small lookup in this session. Send a wide one to a research worker first, so
that your context stays free. Never spend a question on a fact.

| Question | Verdict |
|---|---|
| "Is this for every user, or only for admins?" | Decision: ask |
| "Which module writes the session record?" | Fact: look it up |
| "When 2 edits disagree, which one wins?" | Decision: ask |
| "Does the parser accept a missing column?" | Fact: look it up |

A technology choice is yours to make from the operator's answers. Ask the
constraint behind it ("must this work with no network?"), not the choice.

## 2. Read what exists, then write the PRD

Read an input file in full. On every path, do not ask again what it answers.
Record its design decisions in the brief as settled. Its gaps, contradictions
and unstated decisions are your question list.

Read `ai_docs/plans/<slug>/decisions.md`, the project glossary and the ADRs
of the area, when they exist. A decision already recorded there is settled.

The rest of this section is for a path with a PRD. Draft the whole PRD from
[the template](references/templates.md) before the first question. Use the
operator's words and what the project shows: its docs, issues, telemetry and
code. Do not ask the operator to fill in the template.

**Never invent a requirement.** Each statement comes from the operator, from
a source you can name, or has 1 of these marks:

| Mark | Use it for |
|---|---|
| `TBD - validate by <method>` | a value nobody knows. Never make up a number. |
| `Assumption - validate by <method>` | a claim with no proof |
| `(proposed)` | an item that you wrote, until the operator confirms it |

A method is user interviews, analytics or a prototype. An evidence item
without a source is an assumption. These belong to the operator: the MVP, the
exclusions, the success measure, why today's options fail, and why now. When
the input does not state one, put it under Open Questions.

**Keep the build out.** No architecture, file path, library or task list. A
limit such as "must work with no network" is a constraint: keep it. When the
operator names a design ("use Redis"), move it to Decisions in the brief.

The PRD has no acceptance criteria: the spec covers behaviour. When the
operator wants criteria first, queue a task for `product-lead`, whose
`product-requirements` skill writes them.

**Check the PRD**, your own or the operator's:

- Problem: specific, with evidence or the assumption mark. It says why
  today's options fail and why now.
- Users: the primary user is a named role, not "users".
- Hypothesis: the outcome can be measured.
- Scope: the MVP and the exclusions are both written.
- Build: no implementation detail.

Repair a failed line from what you know. What only the operator can repair is
an open question.

The operator's PRD is a file that they call a PRD, or that states the
problem, the users and the scope. A missing part is a question, not a reason
for a second PRD. Do not edit it: record the answers in the brief.

## 3. Ask 1 question at a time

Create `brief.md` with its Idea and PRD sections before the first question.
For only a PRD, create it when the first entry comes that the PRD has no place
for: a design, a term, an open prototype, or an answer about the operator's
own PRD. Start the first message with the idea in 1 sentence and the path of
the PRD. The operator corrects it there, so ask no separate confirm question.

- Start with scope, on every path. Ask the Open Questions of the PRD first.
  An answer that removes a branch removes its questions.
- When the path has a PRD and you found no evidence, ask 1 time for proof.
  Recommend to record the problem as an assumption, and name the method.
- Then walk each design branch in the order of dependency: a question comes
  after the questions whose answers it needs. Ask only what the PRD leaves
  open.
- Give each question your recommended answer and 1 sentence of reason.
- Word the question so that "yes" accepts the recommendation.
- When a question has real alternatives, list at most 3. Mark each one as
  hard to reverse or easy to reverse.
- A vague user or a missing measure gets 1 follow-up question.
- A skip, or a second vague answer, closes any question: do not ask it again.
  For a decision, take your recommendation: `(assumed)` in the brief,
  `(proposed)` in the PRD. For an unknown value or a claim, write its mark.
- Use the question tool of your harness when it has one. Otherwise write the
  question as plain text and end your turn.
- A worker with no channel to the operator sends the question with
  `horch tell orchestrator "[<role>] QUESTION: ..."`, with the same
  recommendation and reason. Until the answer arrives, treat that decision
  as section 7 says.
- A worker queues no task: it asks the orchestrator to queue it.

When an answer shows that an earlier decision was wrong, change it in the
files and say so.

When the operator has to see it run to decide (a state model, a screen, a
piece of business logic), do not guess. Queue a prototype or research task
for a worker, mark the decision `(open: prototype)` in the brief, and go on
with the branches that do not depend on it.

## 4. Sharpen the language

- When the operator uses a term in a way the glossary does not, say so at
  once and ask which meaning is right.
- When a word is vague or does 2 jobs, propose 1 exact term for each job.
- Test a rule with a concrete case at its edge: "a user cancels after the
  refund starts: what happens?" Ask the operator to decide the case.
- When the operator says how something works, check the code. When the code
  disagrees, show both and ask which one is right.

Record each resolved term under New terms. Record an ADR candidate only when
all 3 are true: the decision is hard to reverse, a later reader would not
understand it without the reason, and real alternatives were rejected.

## 5. Write as you go

Update the files after each answer, so that a compaction loses nothing. Each
answer is 1 line under Decisions, when the path has a brief. When it changes
the PRD you wrote, also correct that section and remove the question from
Open Questions.

`brief.md` has the 8 sections of [the brief template](references/templates.md),
in its order. Mark the source of each decision, as the template shows.

Write module names, not file paths. Use the words of the glossary. A brief
covers 1 milestone, unless the operator chose more.

## 6. When to stop

Stop when each open question is one the spec writer can settle from the code
and these files. Test each one: it passes when the code, a recorded decision
or a decision in the files gives its answer, when a skip closed it, or when it
is an unknown with a validation method that no decision waits for. It fails
when its answer needs intent, scope, a priority, taste or a trade-off
(section 1). An `(open: prototype)` decision fails until its result is in and
the operator decides. Stop when 0 open questions fail. Then:

1. Read the files back once. Fix a decision that contradicts another one.
   Run the PRD check of section 2 again.
2. End the brief with the line `Write the spec to ai_docs/plans/<slug>/spec.md.`
3. Send the operator 1 message. Leave out the lines of a file that this path
   does not have.
   - The path of the PRD, then the problem, the hypothesis and the MVP in 1
     line each.
   - `Problem: validated | assumption`, `Users: concrete | generic`,
     `Metrics: defined | TBD`, and the count of open questions. For
     `generic`, propose a narrower role.
   - Each `(proposed)` and `(assumed)` item.
   - The path of the brief and the count of decisions.
   - The next step, with 1 line on what it does: a spec writer turns the
     brief and the PRD into `ai_docs/plans/<slug>/spec.md`.
   - The question: are the files what you mean?

   A weak state does not block. Do not act on the brief before that answer,
   except when the operator is absent (section 7). On yes, remove the
   `(proposed)` marks and set the status of the PRD you wrote to `CONFIRMED`.
4. Go on to the Spec step of "From a rough idea to tickets" in the
   orchestrator briefing: run `horch ledger task "Write the spec <slug>"
   --persona spec-writer --file ai_docs/plans/<slug>/brief.md --check none`.
   horch then starts its worker. A worker that ran this interview reports the
   paths (path rule) and the count of decisions to the orchestrator instead,
   also for only a PRD.

**For only a PRD, or a PRD of work that fits 1 ticket**, skip step 2 and queue
no spec task. The next step in the message is then:

- Work that fits 1 ticket: 1 ledger task that links the PRD, and the brief
  when there is one (path rule).
- Larger work: "grill me on milestone 1 of `<path of the PRD>`". It settles
  the design and ends in a spec.

For only a PRD, name the next step and do not start it.

Do not stop early because the list is long. Do not continue past the stop
rule: each extra question costs the operator time.

## 7. When the operator is absent

Do not wait. Write the files with your recommendation for each decision you
could not ask, marked as for a skip (section 3). The PRD stays `DRAFT`. List
the assumed decisions first in your next message to the operator. A product
direction with no recommendation is the only decision that stops the work.
