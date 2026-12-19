---
name: book-clean-architecture
description: Use when a review or a design must decide which layer owns some logic, keep business rules free of a database or web framework, cut a dependency cycle between packages, swap a framework or a data store, or compute instability, abstractness and distance for a component. Gives a 7-check grade, located failures and 1 fix for each.
---

# Layered architecture review

Our own skills and the project's rules win when this book says something else.

This skill applies the dependency rule and the component principles. It
ends in an integer grade from 0
to 10, a list of what failed, and 1 fix for each failure. The skill is advice
first. Edit files only when the requester asks for an edit, and only inside
the part they named.

Code-level readability belongs to `book-clean-code`. Module depth and
interface design belong to `book-software-design-philosophy`.

## Pick the file

| The request is about | Open |
|---|---|
| Which layer owns some logic, isolating rules from a database or web framework, hexagonal or onion layouts, swapping a framework or store, module boundaries, dependency direction | `references/layered-architecture.md` |
| A component review: grouping classes into packages, package cycles | both files |
| Only the instability, abstractness or distance numbers | `references/component-metrics.md` |

## Workflow

1. Check the input. If the requester gives neither code nor a sketch of the
   design, do not grade. Ask the requester for the module, interface, diff
   or change to look at. In a fleet, send that question to the orchestrator.
2. Open the files that the table names. A request for the numbers only
   ends here: report each number with its inputs, and give no grade.
3. Answer the 7 checks of `references/layered-architecture.md` against the
   material. Record pass, fail or unknown for each. Tie every fail to a
   place in the material: a file, a package, a class or an import.
4. Compute the grade with the rule below. Never give a grade without the
   list of failures beside it.
5. For each failure, write 1 fix. Name its principle and the exact place.
6. Put fixes inside the requested scope in 1 group, and fixes outside it in
   a second group of optional follow-ups with 1 reason each. Never widen an
   edit on your own.
7. State the limits of the review: which part you graded, and what you
   could not see, for example the callers of a module.

## Grade

Map the count of passes to a grade:

| Passes | 7 | 6 | 5 | 4 | 3 | 2 | 1 | 0 |
|---|---|---|---|---|---|---|---|---|
| Band | 9-10 | 9-10 | 6-8 | 6-8 | 3-5 | 3-5 | 0-2 | 0-2 |
| Grade | 10 | 9 | 8 | 6 | 5 | 3 | 2 | 0 |

A check with too little evidence is unknown. Ask the requester for the
missing fact, in a fleet through the orchestrator. Do
not count it as a pass or a fail. Give the grade only when every check is
settled, or give the range that the unknowns allow and say so.

## Rules for every review

- Each finding names a location and the principle. "`billing` imports
  `scheduling.db` (source references point inward)" is a finding. "Could be
  cleaner" is not.
- Edits stay inside the requested scope. During a bug fix, fix the bug and
  list other problems as follow-ups.
- Refactor in small steps that tests cover. Keep refactors and new features
  in separate commits. Before you change code that has no tests, add tests
  that pin its current behavior.
- Leaving a cycle or a misplaced rule alone can be right when the code
  seldom changes. Say so when it applies.
- An example that queries a database binds values as parameters. It never
  pastes values into query text.
- An example that needs configuration takes it through a constructor or an
  argument. It never reads a secret, key or credential from the environment
  or from a file.
- An implementation keeps the promise of its interface. It does not lose
  data, return stale data, or raise an error type that the interface does
  not declare.

## What this skill touches

- Reads: source files, diffs, interfaces and design documents that the
  requester names. The skill needs them to find and locate problems.
- Writes: only the code files the requester asks you to change, and only
  inside the requested part.
- Hosts: none. The skill uses no network.
- Programs: none. The formulas in `references/component-metrics.md` are
  worked by hand.
