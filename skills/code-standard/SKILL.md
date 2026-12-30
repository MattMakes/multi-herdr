---
name: code-standard
description: Use when you write, change or review code in any language, also when the change is small or urgent. Load it before you edit the code. States the fleet's 9 code rules and the order of authority between the project's own AGENTS.md and linters, these rules, the craft skills and the books.
---

# Code standard

These are the fleet's house rules for code. Apply them to every line that you write, change or review.

## Order of authority

1. The project's own `AGENTS.md` and linters.
2. `code-standard` (this skill).
3. The craft skills.
4. The books.

A higher source wins over a lower one. When the project's `AGENTS.md` or a linter of the project disagrees with a rule here, do what the project says.

## 1. Newspaper order

A file tells its story from the top: the headline (the public or highest-level function) first, the details below it. A test file too: the tests first, then the helpers that they call. A reader can stop early and still know what the code does.

1 level of abstraction in each function: it calls named steps, or it does 1 detail, such as a comparison, a parse or a text format. It does not do both.

## 2. No comments

A name, a type, a test or an ADR says it. Exception: text that a program reads (a lint directive, a `SAFETY:` note, a licence header, `--help` text). A project that requires public API docs wins for its API docs.

## 3. Expressive names

A name says what the thing is for. No abbreviation that the domain does not use. A boolean reads as a fact.

This holds for each name, also for a local variable and in a test: `config`, not `cfg`, and `file`, not `f`. An idiom of the language stays, such as `i` for an index.

## 4. Function shape

Extract a piece when it has 1 job that you can name, and the name tells the reader more than the code does. Never extract to reach a line count. Never add a function that only passes a call on. The limits of the project's analyzer are the only numeric limits.

## 5. Deep modules

A small interface hides much work. Many small functions inside a module are good. Many small modules with wide interfaces are not.

## 6. Duplication

Remove a repeated decision. Two pieces of code that look the same and change for different reasons stay apart.

Do not write again what the project or its packages already have:

- Run 1 search for each part of the work. Never cut a search result: narrow the search instead.
- Before you add a package, list what the present packages offer for the need.
- Your report has 1 line for each near match that you read: used, extended or refused, and why.

## 7. Errors

Handle an error where the code can act on it. Never hide one. Write no handling for a case that cannot occur.

After each write to an outside system, read the status in the answer, not only the exit code, before the next write.

## 8. Tests

Each test fails on a fault that you can name. It runs real code, checks 1 behavior and reads as a statement of that behavior. When its name needs "and", write 2 tests. No test that repeats the implementation, checks a mock, or exists for coverage.

## 9. Change size

Improve the code that the task changes. Leave other code alone and report it.
