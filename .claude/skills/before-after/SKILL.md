---
name: before-after
description: Use when the operator types /before-after, or asks whether a finished change made things better or worse, "did we lose anything", "measure the before and after", or wants proof that a condensation, rewrite, refactor, prompt change, skill change or new feature only improved things. Compares 2 states of the repository with rounds of questions and answers - one agent writes questions and an answer key from the before state, a second agent that sees only the questions answers them from the after state, a third grades - and ends with a table and an accuracy percentage. Run it after the change is built and before it merges.
---

# Before and after: measure a change with questions

A change is finished. This skill measures what a reader or a user can still
find out afterwards (the loss round) and what they can find out only now (the
gain round). The result is a number and a list of losses. The operator makes
the call; this skill fixes nothing.

Three agents, and each sees only its own side. That separation is the method:
an agent that has seen the answers, or the other state, cannot test recall.

## 1. Fix the 2 states and the scope

1. **After** is the checkout that holds the finished change. **Before** is
   the commit the change started from: `git merge-base HEAD origin/main`,
   unless the operator names another.
2. Check out the before state beside it, never over it:
   `git worktree add --detach .claude/worktrees/before-<slug> <before>`.
3. Name the scope in 1 line: the paths that changed (`git diff --stat
   <before> HEAD`) and who uses them. Pick the reader the questions are for:

   | The change | The reader | A question asks |
   |---|---|---|
   | Docs, decision records, a handbook | a contributor or an agent at work | why a design is so, which rule holds and its reason, what was rejected |
   | A teammate briefing or a skill | the agent that receives it | what to do in a situation, in which order, what never to do |
   | Code behind a command or an API | the user of that command | what it does for an input, what it refuses, what it guarantees |

4. Make a folder outside both checkouts for the files of the run (the
   session scratchpad). Nothing of the run is committed.

## 2. Loss round: questions from before, answers from after

**Question writer** (works only in the before checkout). Brief it to:

- Write N questions (30 unless the operator says otherwise) that the reader
  of step 1 really needs answered. Each has 1 specific answer that the before
  state states or shows, with its reason when there is one.
- Spread them over the changed areas in proportion to their size, and say
  how many come from each. Include the areas the change deleted on purpose:
  the report scores them apart.
- Write no trivia (dates, counts, names of authors), no question about the
  files themselves, and none whose wording a text search can match.
- Write 2 files: `questions.md` (the numbered questions and nothing else)
  and `key-before.md` (per question the answer, 2 or 3 key points for the
  grader, the source path and its area).
- Reply with the questions only. For behaviour, the key holds the command
  it ran and the output it saw.

**Answerer** (works only in the after checkout). Give it `questions.md` and
nothing else. Brief it to:

- Use no git history (`git log`, `show`, `diff`, `blame`, `.git/`), no other
  checkout, and no file of the run except `questions.md`.
- Search the way the reader would: the docs and instruction files first,
  then the code. For behaviour, run the command.
- Never guess. `NOT FOUND` is a correct result of the test.
- Write `answers-after.md`: per question the answer, `Found in` (docs,
  instruction file, code, ran it, not found) and the evidence path.

Do not read `key-before.md` yourself before the answers exist, and never
pass a question's source to the answerer.

## 3. Gain round: questions from after, answers from before

Run the same 2 roles with the checkouts swapped: the writer reads only what
the change added or rewrote in the after state, and the answerer works in
the before checkout. A question the before state cannot answer is a gain.
Skip this round only when the change adds nothing (a pure deletion), and say
so in the report.

## 4. Grade

Start a third agent as grader. It gets the key and the answers of a round
and neither checkout. Per question it gives `full` (every key point), `part`
(some) or `miss` (none, wrong, or not found), with 1 line of reason. A wrong
answer given with confidence is a `miss` and is marked `wrong`: it is worse
than a gap. The session that made the change does not grade it.

Accuracy = (full + part / 2) / N, as a percentage. Also count `full` alone.

## 5. Report

Lead with the 2 numbers: kept (loss round) and new (gain round, the share
the before state could not answer). Then:

1. 1 table per round: number, topic of the question, area it came from,
   result, where the answer is now.
2. The score per area. An area that was deleted on purpose has its own row.
3. Each `part` and `miss` of the loss round in 1 line: what is gone, and
   whether it is a reason, a fact or an incident. Each `wrong` first.
4. Any statement of the after state that the before key contradicts.
5. The limits: N, the areas with no question, and that an answerer with the
   question in hand finds more than a reader without it.

Do not call the change good or bad, and do not repair a loss in the same
turn. The operator decides which losses to restore and which were the point
of the change.

## 6. After the operator decides

- A restored loss is re-tested with a new answerer and the same question.
  Do not re-ask the questions that passed: the answers are now known.
- For a second full measurement, write new questions. A reused set measures
  how well the change was fitted to the set.
- Remove the before checkout (`git worktree remove
  .claude/worktrees/before-<slug>`) and stop the 3 agents.
