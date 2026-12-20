# Structural score

## The 8 checks

Answer each with yes or no. For every "no", write the action that would turn
it into a "yes".

| # | Check | Action when it fails |
| --- | --- | --- |
| C1 | Tests that exercise the code in scope pass before any work begins. | Get them green, or write characterization tests for the paths no test calls (see `safe-edit-loop.md`). |
| C2 | The smell being targeted has a catalogue name. | Identify it in `smell-catalog.md` before touching code. |
| C3 | Each function does 1 job at 1 level of abstraction, and stays inside the limits of the project's analyzer. | Extract a function for each piece with 1 job that you can name, when the name tells more than the code. Never extract only to reach a line count. |
| C4 | Every class has a single reason to change. | Extract class along each separate reason. |
| C5 | No decision is repeated. Code that looks the same but changes for different reasons stays apart. | Pull the repeated decision out into a single function, or up into a shared base class. |
| C6 | Branching on a type code uses polymorphism wherever that fits. | Replace conditional with polymorphism, or with a strategy when an object may switch type while running. |
| C7 | The work moves in small increments, and a test run confirms every one. | Split the work into smaller steps and run the tests after each one. |
| C8 | After the change, the code reads more clearly than before. | Rename to reveal intent, extract explaining variables or functions. |

Score only what you observed. Before any edit, C7 fails, and the report
lists it under planned checks when the plan is made of small test-verified
steps. C8 passes before edits if the current code already reads clearly.

## From checks to score

Score = passed / 8 x 10, rounded half up to a whole number. Use this table so
that the rounding is always the same:

| Checks passed | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Score | 0 | 1 | 3 | 4 | 5 | 6 | 8 | 9 | 10 |

Example: 6 checks pass. 6 / 8 x 10 = 7.5, which rounds up to 8.

## Severe-smell cap

When 1 or more smells rate as severe, 6 is the highest allowed score. Take the lower of
the table value and 6.

A smell is severe when any of these is true:

- a class mixes 3 or more unrelated areas of change;
- a function, a class or a parameter list fails the project's analyzer;
- the same type switch appears in 4 or more places (an unsourced starting
  value).

Example: a booking service passes 7 of 8 checks (table value 9). One of its
classes mixes seat, payment and email logic. That class is severe, so
the score is 6. Report it as a large class (bloaters) and recommend extract
class 3 times, once for each area of change.

## What a score means

| Score | Meaning |
| --- | --- |
| 9 to 10 | No obvious smells. Each function does 1 thing, names say what they mean, no decision is repeated, and a test fails on each fault that the changed paths could have. Give this band only when C1 passes. If C1 fails or the tests of the code in scope are unknown, the score is at most 8. |
| 7 to 8 | Sound structure with a small number of local smells. |
| 5 to 6 | Several smells, but the overall structure mostly holds. |
| 4 | Smells in many places. Plan the work in stages. |
| 0 to 3 | Smells are everywhere, or there are no tests that make change safe. |

Always state the score, the smells that pulled it down, the refactorings
that would lift it to 10, and the test evidence for the code in scope as its
own line.

## Size thresholds

The project's analyzer sets the only size limits. The counts below that are
not size limits are unsourced starting values.

| Smell | Present when |
| --- | --- |
| Long function | the analyzer flags its length, or it does more than 1 job |
| Large class | the analyzer flags its size, or it has more than 1 reason to change |
| Long parameter list | the analyzer flags its parameter count |
| Shotgun surgery | 1 logical change needs edits in 5 or more files |
| Middle man | over half of the class's methods do nothing but pass the call on |
| Duplicated code | the same decision appears in more than 1 place and changes for the same reason |
