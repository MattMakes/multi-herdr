---
name: book-refactoring-patterns
description: Use when someone wants a specific file, function, class or module refactored, asks which smells a named piece of code has, names a refactoring such as extract function or replace conditional with polymorphism, or wants named code reshaped before a planned feature. Diagnoses the smells, scores the structure from 0 to 10, maps each smell to named behavior-preserving refactorings, and applies them in small steps that the project's tests confirm. Do not use for general advice on writing software when no code is named.
---

# Refactoring patterns

`code-standard` and the project's own rules win when this book says something
else.

Improve the shape of code without altering what it does. Find the smells,
name them, pick the catalogued refactoring for each, and move in steps small
enough that a test run proves nothing broke.

In this skill, the user is whoever gave the task. A worker in a fleet sends
each question or approval request to the orchestrator as a message, and does
not wait for a person in the chat.

## When to start, and when not to

Start only when the user points at code: a file, function, class, module, or
a refactoring they want applied to named code. A question about software
design in general, with no code attached, is not a job for this skill.

If the user has not said which code to look at, ask them. Do not sweep the
whole project on your own initiative.

When the user asks *whether* to refactor, use the decision rules in
`references/strategy.md` before anything else. Sometimes the right answer is
to leave the code alone.

## Workflow

1. **Fix the scope.** Write down the files and symbols the user named. Only
   these may be edited. Everything else you notice becomes a suggestion.
2. **Diagnose.** Read the code in scope. For each smell, record its name,
   its family, its severity, where it sits (file and line or symbol), a
   primary refactoring and, where the catalogue gives one, a secondary one
   from `references/smell-catalog.md`. A smell with no family or no
   refactoring is not ready to report.
3. **Plan.** Order the refactorings into small steps. Put steps that make
   later steps easier first (for example, extract before move).
4. **Score.** Answer the 8 structural checks in `references/scoring.md` on
   what you observed, convert the result with the table there, and apply the
   severe-smell cap. A planned step is not an observed pass.
5. **Stop here if the user asked only for a diagnosis.** Deliver the report
   below.
6. **Edit, only on request.** Follow the loop in
   `references/safe-edit-loop.md`: passing tests that exercise the code in
   scope first, 1 structural change, run the tests, keep or undo, repeat.
7. **Report.** Use the format below.

## Report format

```
Score: <n>/10  (<passed>/8 checks; severe-smell cap: yes|no)
Test evidence: <tests that exercise the code in scope, and their result | unknown>
Failed checks:
  - <check>: <action that fixes it>
Planned checks: <C7: the plan's steps are small and test-verified | none>
Smells:
  - <name> [<family>] at <location>
    primary: <refactoring>   secondary: <refactoring | none>
Plan:
  1. <small step>
  2. ...
Edits made: <none | list of steps, each with its test result>
Uncommitted changes: <files>   Proposed commit message: <text>
Suggestions outside the request:
  - <location>: <issue> -> <named refactoring>
```

## Rules that always hold

- A refactoring keeps observable behavior the same. Never mix a structural
  change with a behavior change, a bug fix, a new feature, or an edited test
  expectation in one step.
- If you discover a bug, stop. Describe it to the user and get their answer
  before anything that changes behavior.
- Edit only code inside the request. Anything else you spot (a poor name, a
  long function, dead code, a missing guard clause) goes in the suggestions
  list with its location and the refactoring that would fix it.
- Never delete code that lies outside the request. Report unused or
  unreachable code as a dispensable smell and recommend its removal.
- Do not commit unless the user has said commits are allowed for this task.
  Without that permission, leave changes in the working tree, list them, and
  offer a commit message that names the refactorings applied.
- Never run a version-control command that reverts, resets, stashes, checks
  out over, or otherwise discards state, unless the user allowed it for this
  task. To back out a failed step, undo your own edit by hand.
- Never deploy anything or touch a production environment. Migration
  strategies in `references/strategy.md` are advice for the user's own
  release process.
- This skill is self-contained. Do not point the user to other skills and do
  not search for or install any.

## Failure handling

| Situation | What to do |
| --- | --- |
| Suite is red before you begin | Report the failing tests by name. Make no edit until they pass or the user tells you how to proceed. |
| No test exercises the code in scope, and writing characterization tests is impractical | Explain what could break. Recommend not editing, or get the user to explicitly take on that risk. |
| A step breaks a test, and the reduced step breaks one too | Undo all your own steps for that refactoring, report the smell and the refactoring that could not be completed, and stop. |
| Target code not named or not in scope | Ask which code to examine. |

## What this skill touches

- **Reads:** the source and test files the user names for refactoring. It
  reads them to find smells and to know what the tests cover.
- **Writes:** files of source or tests that fall within the refactoring
  request, and only after the user asks for edits. Test files are written only for
  characterization tests the user has agreed to.
- **Runs:** the test command the project already uses, after each step, to
  prove that behavior is unchanged. A commit through the project's version
  control, and only with the user's permission to commit during this task.
- **Hosts:** none. The skill needs no network access.

## References

- `references/scoring.md`: the 8 checks, the score table, severity, bands
  and size thresholds.
- `references/smell-catalog.md`: the 5 smell families, each smell and its
  refactorings, and the rule of three.
- `references/safe-edit-loop.md`: preconditions, the step loop, undo and
  commit handling.
- `references/strategy.md`: when not to refactor, large-change strategies,
  and performance concerns.
