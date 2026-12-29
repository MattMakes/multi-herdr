---
name: grill
description: Use when the operator brings an idea, a document, a PRD or a spec to build from, before any spec is written. Interviews the operator one decision at a time, each with a recommended answer, and writes the settled decisions to the run's brief file.
---

# Grill

Reach a shared design with the operator before anyone writes a spec. You ask,
the operator decides, and the file `ai_docs/plans/<slug>/brief.md` holds the
result. The spec writer builds from that file and does not reopen it.

Skip this skill for work that fits 1 ticket. Queue that work as a ledger task.

## 1. Decisions, not facts

Ask only what the operator alone knows: intent, scope, priorities, taste, and
trade-offs they have to own.

How the code works today is a fact. Find it yourself and record it. A small
lookup you do in this session. A wide one goes to a research worker first, so
that your own context stays free. Never spend a question on a fact.

| Question | Verdict |
|---|---|
| "Is this for every user, or only for admins?" | Decision: ask |
| "Which module writes the session record?" | Fact: look it up |
| "When 2 edits disagree, which one wins?" | Decision: ask |
| "Does the parser accept a missing column?" | Fact: look it up |

A technology choice is yours to make from the operator's answers. Ask the
constraint behind it ("must this work with no network?"), not the choice.

## 2. Start from what exists

The input is an idea in chat or a file.

- A file (a document, a PRD, a spec): read it in full first. Ask only about
  its gaps, its contradictions and the decisions it does not state. Do not
  ask again what it already answers.
- An idea in chat: write the operator's words to the Idea section before the
  first question.

Read `ai_docs/plans/<slug>/decisions.md`, the project glossary and the ADRs
of the area, when they exist. A decision already recorded there is settled.

## 3. Ask 1 question at a time

- Start with scope. An answer that removes a branch removes its questions.
- Then walk each branch in the order of dependency: a question comes after
  the questions whose answers it needs.
- Give each question your recommended answer and 1 sentence of reason.
- Word the question so that "yes" accepts the recommendation.
- When a question has real alternatives, list at most 3. Mark each one as
  hard to reverse or easy to reverse.
- Use the question tool of your harness when it has one. Otherwise write the
  question as plain text and end your turn.
- A worker with no channel to the operator sends the question with
  `horch tell orchestrator "[<role>] QUESTION: ..."`, with the same
  recommendation and reason. Until the answer arrives, treat that decision
  as section 7 says.

When an answer shows that an earlier decision was wrong, change that decision
in the file and say so.

When a question cannot be settled in words, because the operator has to see
it run (a state model, a screen, a piece of business logic), do not guess.
Queue a prototype task or a research task for a worker, mark the decision
`(open: prototype)` in the file, and go on with the branches that do not
depend on it.

## 4. Sharpen the language

Use the interview to make the words exact. Read the project glossary first.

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

Create `ai_docs/plans/<slug>/brief.md` after the first answer. Update it
after each answer, so that a compaction loses nothing. Sections, in order:

```
## Idea
The operator's words.

## Decisions
1. <question> - <answer> (operator | orchestrator | assumed)

## Out of scope
- <what was rejected> - <why>

## Modules expected to change
- <module> - <what changes>. Mark a module that is new.

## Test expectations
- <the behaviour that must be proven, and at which seam>

## New terms
- <term> - <meaning>. A candidate for the glossary.

## ADR candidates
- <a decision that is hard to reverse>
```

Write module names, not file paths. Use the words of the glossary.

## 6. When to stop

Stop when each open question is one the spec writer can settle from the code
and this file. Test each open question: it passes when the code, a recorded
decision or a decision in the file gives its answer. It fails when its answer
needs intent, scope, a priority, taste or a trade-off (section 1). Stop when
0 open questions fail. Then:

1. Read the file back once. Fix a decision that contradicts another one.
2. End the file with the line `Write the spec to ai_docs/plans/<slug>/spec.md.`
3. Tell the operator the path and the count of decisions. Ask the operator
   to confirm that the brief is what they mean. Do not act on the brief
   before that answer, except when the operator is absent (below).
4. Go on to the Spec step of "From a rough idea to tickets" in the
   orchestrator briefing: run `horch ledger task "Write the spec <slug>"
   --persona spec-writer --file ai_docs/plans/<slug>/brief.md --check none`,
   then run the `horch spawn` line that it prints. A worker that ran this
   interview does not queue tasks: it reports the brief path and the count
   of decisions to the orchestrator instead.

Do not stop early because the list is long. Do not continue past the stop
rule: each extra question costs the operator time.

## 7. When the operator is absent

Do not wait. Write the brief with your recommendation for each decision you
could not ask, marked `(assumed)`. List those decisions first in your next
message to the operator. A product direction with no recommendation is the
only decision that stops the work.
