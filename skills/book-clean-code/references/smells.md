# Smells

A smell is a visible symptom of a design fault underneath. Name the smell, then
give the fix that targets it.

| Group | Smell | Fix |
|-------|-------|-----|
| Comments | Commented-out code, or a comment that no program reads | Say it with a name, a type, a test or an ADR, then delete the comment. Version control keeps old code. A comment that a program reads stays: a shebang, a lint or type-checker directive, a `SAFETY:` note, a licence header, `--help` text. A project that requires public API docs keeps them. |
| Build and test | Building or testing needs more than 1 command | Wrap the steps in 1 script or task. |
| Functions | Flag arguments, output arguments, dead functions | See `functions.md`. Delete what nothing calls. |
| General | The same decision made in 2 places | Remove the repeat. Code that looks the same but changes for different reasons stays apart. |
| General | Mixed levels of abstraction in 1 function | Move the low-level lines into a function that has 1 job you can name. |
| General | A method more interested in another object's fields than its own | Move the method to that object. |
| General | Bare literal numbers | Give each one a named constant (`MAX_RETRIES = 3`). |
| General | Dense one-liners that hide intent | Spread them out with named intermediate values. |
| General | Suppressed warnings or skipped tests | Fix the cause, then remove the suppression or the skip. |
| General | Behavior that surprises a reader | Make the name or the structure match what the code does. |
| General | Untested boundaries | Add boundary tests (`testing.md`). |
| Names | See the table in `naming.md` | Rename. |
| Tests | Slow, order-dependent, or missing tests | See `testing.md`. |

## When to leave a smell

When code is settled and seldom edited, a fix can cost more than it gains.
Report the smell, say that the code is stable, and let the requester decide.
Code outside the task stays as it is.

## Worked example: a cryptic function

Input: a 25-line function `go(p, q, z)`. The flag `z` picks one of 2 unrelated
branches. The body uses the literals `37` and `0.15`.
There are no tests.

Rating: 3 to 4. Several jobs, misleading names, no tests.

Fixes to reach 10:

1. Rename `go`, `p` and `q` so that each name states its purpose.
2. Remove the flag `z`. Split the 2 branches into 2 named functions.
3. Give `37` and `0.15` constant names that say what they mean.
4. Add tests for both new functions, including the boundaries of each branch.
