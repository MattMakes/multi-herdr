# Safe edit loop

Use this file only once the user has requested changes to the code.

## Before the first edit

1. Run the project's existing test command.
2. If any test fails, stop. Name each failing test (for example, "2 of 50
   fail: test_a, test_b") and make no edit. Wait until the suite is green or
   the user tells you how to go on.
3. Find the tests that call each path you will change. A green suite that
   never calls the code in scope proves nothing about it.
4. If a path you will change has no test, propose characterization tests. These
   pin down what the code does today: pick inputs, record the outputs, and
   assert exactly those outputs, even ones that look wrong. Write them only
   after the user agrees.
5. If characterization tests are not practical, say what could break
   unnoticed. Recommend against editing, or ask the user to accept that risk
   in plain words before you continue.

## The loop

Repeat for each step of the plan:

1. Make 1 small structural change. Note exactly which lines you changed.
2. Run the tests.
3. Green: keep the change and go to the next step.
4. Red: undo the change (see below). Then cut the step down further, or pick
   another refactoring for the same smell.

Inside a step, never also add a feature, fix a bug, or change what a test
expects. If you find a bug, stop the loop, describe the bug, and ask the user
before any change to behavior.

## Undoing a failed step

Put back only the lines your last step changed, so each file matches its
state just before that step. Do this with your own edit, not with a
version-control command.

The working tree may hold the user's own uncommitted work, even in the files
you touched. That work must survive. For example, if the user has unsaved
edits in 2 files and your field rename breaks 1 test, restore only the rename
lines and leave every user edit as it was.

Do not run any version-control command that reverts, resets, stashes, cleans
or checks out files, unless the user permitted it for this task.

If the smaller step fails too, undo all of your own steps for that
refactoring, report the smell and the refactoring that could not be done,
and stop.

## Stable points and commits

When a group of steps is green, you have a stable point.

- The user allowed commits for this task: commit now. The message names each
  refactoring in the group, for example "Extract function: validate_parcel,
  price_parcel".
- The user did not mention commits: do not commit. List the changed files
  and propose the commit message so the user can commit when they choose.
