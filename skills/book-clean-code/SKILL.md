---
name: book-clean-code
description: Use when code must be cleaned up, simplified or reviewed for readability - unclear names, functions that mix jobs or levels of detail, flag arguments, swallowed errors and null returns, weak unit tests, code smells, or a readability review of a diff or pull request. Gives a 0-10 rating, located fixes with the principle behind each, and rewritten code only inside the requested scope.
---

# Readable code review

`code-standard` and the project's own rules win when this book says something
else.

This skill applies *Clean Code* by Robert C. Martin where it completes our
code standard: names, newspaper order, 1 level of abstraction in each
function, error handling and test design. It gives 1 repeatable way to judge
how easy code is to read and change, to explain each fix by the principle it
serves, and to change code only where the requester asked.

## Before you start

- Nothing to look at (no code, and no account of it): ask the requester for
  the code, or for the exact question, before you give any rating. In a
  fleet, send that question to the orchestrator.
- Code too big to read in full: pick a part, say which part you rated, and say
  that the rating says nothing about the rest.
- Module depth and interface design belong to `book-software-design-philosophy`.
  Layers and dependency direction belong to `book-clean-architecture`.

## Workflow

1. Read the code the requester named. Note its language, so that you follow
   that language's casing and naming customs.
2. Find which of the 5 areas the request or the code touches: naming,
   functions, error handling, tests, smells.
3. For each area in play, open only its reference file (table below). Leave
   the other reference files closed.
4. Run the quick check (below) for a fast first picture.
5. Rate the code with the bands (below).
6. List each fix. Each fix names a place in the code (file, function or line)
   and the principle that makes it better.
7. If the requester asked for changes, rewrite only that part. Put everything
   else in a "Suggestions" list and leave that code as it is.

| Area | Open this file |
|------|----------------|
| Names of variables, functions, classes | `references/naming.md` |
| Jobs, parameters, side effects, order in the file | `references/functions.md` |
| Errors, error context, null returns | `references/error-handling.md` |
| Unit test design, test-first cycle | `references/testing.md` |
| Warning signs and their fixes | `references/smells.md` |

## Rating bands

Give a whole number from 0 to 10. Name its band in 1 line. Then list what
would bring the code up to 10. Never give the number without that list.

| Rating | What the code looks like |
|--------|--------------------------|
| 9-10 | Names show intent. Each function does 1 job at 1 level of abstraction. Errors are handled the same way everywhere. Tests are thorough and themselves clean. |
| 7-8 | Clean on the whole. A few names are vague, a few functions mix jobs, or some edge cases have no test. |
| 5-6 | Good and bad habits side by side. Some repeated decisions, or errors handled one way here and another way there. |
| 3-4 | Functions that do several jobs, names that mislead, tests weak or missing. |
| 1-2 | Close to unreadable: bare magic numbers, one- or two-letter names, no structure, no tests. |
| 0 | Reserve for code that cannot be read at all. |

## Quick check

Ask each question. Every "no" gives the action next to it.

| Question | Action on "no" |
|----------|----------------|
| Does each function name tell you what it does, without reading the body? | Rename it to state its intent (`naming.md`). |
| Does each function do 1 job at 1 level of abstraction? | Extract a piece that has 1 job you can name (`functions.md`). |
| Does the file read from the top, headline first and details below? | Move each caller above the functions it calls (`functions.md`). |
| Is the code free of comments and commented-out blocks? | Say it with a name, a type, a test or an ADR, then delete the comment. |
| Does error handling sit apart from the main logic? | Move the handling to the place that can act on the error (`error-handling.md`). |
| Does each class have 1 reason to change? | Split it along its separate jobs (`functions.md`). |
| Does each test fail on a fault that you can name? | Rewrite or delete it (`testing.md`). |
| Is each decision made in 1 place? | Remove the repeated decision (`smells.md`). |
| Do the literal numbers have names? | Give each one a named constant (`smells.md`). |

## Scope rules

- Change code only inside what the requester asked for. Every other finding
  is a suggestion that the requester decides on. Do not apply it.
- Refactor in small steps, each one with passing tests. Do not refactor in the
  same step that adds a feature.
- Before you change code that has no tests, add characterization tests that
  pin its current output.

Example: a request to rename a single unclear variable. The module has
300 lines, and it also has 2 functions that mix jobs and a suppressed
warning. You rename that variable and its uses, nothing else. Report the 2
functions and the suppressed warning under "Suggestions".

## Rules for every answer

- Each recommendation names the principle and the location it applies to.
- Any example that queries a database binds values as query parameters. It
  never builds the query text by pasting values into a string.

## What this skill touches

- Reads: whichever source files or diffs the requester points you at. The
  skill needs them to rate and explain the code.
- Writes: only source files the requester wants changed, and only the part
  inside the requested scope. The skill needs this to apply requested fixes.
- Network: none. The skill gives advice and edits text.
- Programs: none. The skill runs no program of its own.
