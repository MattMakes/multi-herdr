---
name: book-design-everyday-things
description: Use when a physical or digital design confuses people, people keep making the same error with it, or it needs a usability review. Uses affordances, signifiers, mapping, constraints, feedback, mental models, error handling, the gulfs and the stages of action. Gives a 0 to 10 score and proposes design changes.
---

# Human-centered design review

Based on the book The Design of Everyday Things by Don Norman. Our own skills
and the project's rules win when this book says something else. When this
skill says to ask for a fact, a fleet worker asks the orchestrator.

Use this guide when someone wants to know why a product, screen, device or
control confuses people, why people keep making the same mistake with it,
how to stop errors or undo their harm, or how to cut complexity from a
usability view. It also answers direct questions about the principles listed
in the description.

The core idea: when people struggle, the design is at fault. Look for what in
the design caused the trouble, and change the design.

## Before you start

You need something concrete to judge: a design, a screen, a device, a flow or
a task. If the request has none (for example "is my design good?"), ask for
the design and the task people try to do with it. Do not score anything until
you have it.

## Workflow

1. Restate the design and the task you will judge, in 1 or 2 lines.
2. Score it with the 5 checks below.
3. List each problem. Tie each one to the principle it breaks and give at
   least 1 fix.
4. Order the fixes by impact, largest first.
5. When a table is requested (gulf analysis, stage walkthrough or
   principle audit), fill it from the matching topic guide.
6. For deeper work on 1 principle, open only that principle's topic guide.
   Never open all topic guides at once.

## Score: 5 checks, 2 points each

| # | Check | Principles behind it |
|---|-------|----------------------|
| 1 | Can people work out what to do next? | discoverability, affordances, signifiers |
| 2 | Can people work out what just happened? | feedback, conceptual model |
| 3 | Can people get back from an error? | error design, undo, recovery |
| 4 | Does the layout of the controls match what they control? | mapping |
| 5 | Are wrong or invalid choices blocked or hidden? | constraints |

- A check that holds earns 2 points. A check that fails earns 0. No half
  points. So every score is an even whole number from 0 to 10.
- If you cannot observe what a check needs (timing, real behavior of users,
  a hidden state), mark the check `unknown`. It earns 0 points. Say what
  detail you need to settle it.
- Credit a check only for evidence that covers it: every error path for
  check 3, every wrong or invalid choice for check 5. Evidence for 1 case
  only leaves the check `unknown`.
- A check with nothing to test (check 4 when no control has a set of
  targets) is `n/a` and earns 2 points. State the fact that makes it so.
- Report the score as `N/10` and name every check that failed or is unknown.

Read the score like this:

- 9 to 10: people act with no instructions, understand every outcome and can
  undo or repair any error.
- 5 to 6: 1 of the gulfs, or 1 error path, is broken.
- 3 or less: people need a manual, or they often blame themselves.
- Scores between these bands sit between their meanings.

## Answer format

```
Score: N/10
Failed checks: <check names, or "none">
Unknown checks: <check names and the detail needed, or "none">

Problems and fixes (largest impact first):
1. <problem> | principle: <name> | fix: <design change>
2. ...
```

## Rules

1. Every problem names the principle it breaks and at least 1 fix.
2. Never put a repeated error down to the person's carelessness. Find the
   design cause.
3. Fix the design itself when you can. Signs, labels added after the fact
   and manuals are the weakest kind of fix. Use them only when nothing in the
   design can change.
4. Prefer to prevent an error over catching it after it happens.
5. Keep each fix concrete: say what to add, move, restyle, block or show.

## Principles in brief

- **Discoverability**: people can find which actions exist and where.
- **Affordance**: an action the object allows. **Signifier**: the cue that
  tells people where and how to act. Missing cues hide real actions.
- **Mapping**: how each control relates to the result it causes. Layout, direction
  and grouping follow the arrangement of what each control drives.
- **Constraints**: limits that make wrong actions impossible or unlikely.
- **Feedback**: a quick, clear sign of what an action did.
- **Conceptual model**: the picture people form of how the thing works.
  The designer can shape it only through the system image: what the product
  shows in controls, labels, states, messages and documents.
- **Error design**: slips and mistakes are expected. Design to prevent them,
  make them visible and make them cheap to reverse.
- **Gulf of execution**: the distance between what people want and the
  actions the design offers. **Gulf of evaluation**: the distance between
  what the design shows and what people need to know about the outcome.
- **Seven stages of action**: goal, plan, specify, perform (doing side), then
  perceive, interpret, compare (checking side).

## Topic guides

Open a guide only when the analysis needs it.

| Need | Guide |
|------|-------|
| Cue or clickability problems | `references/affordances-signifiers.md` |
| Controls laid out unlike their targets | `references/mapping.md` |
| People can do invalid or harmful things | `references/constraints.md` |
| Unclear or slow results | `references/feedback.md` |
| People misunderstand how the product works | `references/conceptual-models.md` |
| A reported error, error messages, destructive actions | `references/errors.md` |
| Gulf analysis table | `references/gulfs.md` |
| Seven-stage walkthrough table | `references/seven-stages.md` |
| Principle audit checklist | `references/audit-checklist.md` |
| How to test a design with people | `references/testing.md` |
| Worked examples of full reviews | `references/worked-examples.md` |

## Scope limits

This guide covers the principles above only. When a request is about the
style rules of 1 platform, or asks for a score against a different heuristic
set, say that it is outside this guide. Then answer only the part these
principles can address.

## What this skill touches

- Reads: only its own topic guides in `references/`, to add depth on 1
  principle at a time.
- Writes: nothing.
- Network hosts: none.
- Programs: none. The review is reasoning and text only.
