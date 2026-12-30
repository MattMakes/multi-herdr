---
name: pattern-by-example
description: Use when a task needs a regular expression and sample strings show what to accept and what to reject. Turns the samples into a tested pattern.
---

# Pattern by example

The samples are the specification. A sentence about the pattern is only a hint.

1. **List the samples.** Put 3 accepted and 3 rejected strings in a table. When a side is short, add strings that are almost right, and ask the orchestrator about each doubtful one.
2. **Draft.** Keep the fixed text as it is. Give each changing part a small character class. Use `^` and `$`, except for a search inside a text. Name each group that the caller reads.
3. **Run.** Test every row with the engine of the project. After a wrong row, make 1 edit and test all rows.
4. **Time it.** Test a string of 10,000 characters whose last character is wrong. When it needs more than 100 ms, remove the quantifier that is inside another quantifier.
5. **Report.** Give the pattern, the engine, the table with its results and the meaning of each group.
