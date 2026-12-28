# Commits and safe undo

## Know what is yours

Before the first code change of a session, run `git status --porcelain` and
keep the list of files that were already modified. Those edits belong to
someone else. Keep a list of each file you change and what you changed, in
order.

## When a test fails after your change

1. Stop. Do not try to fix the failure by changing more code.
2. Undo only your last change in this session:
   - Reverse only your own hunk by editing it back from your list of
     changes. Do not use a git command to restore the file, because git
     runs here only read-only and for approved commits.
   - If you cannot tell your lines from theirs, stop and ask.
3. Never run a hard reset, `git checkout .`, `git stash` or
   `git clean` on the working tree. They discard work that is not yours.
4. Run the tests again to confirm they pass.
5. Tell the requester what you undid.
6. Try again with a smaller step.

Example: the settings code holds an edit by the requester that is not yet committed. You
pull a helper out of the order code, and one test then breaks. Restore only the
orders module change, leave the settings edit as it is, report the undo,
and extract a smaller piece.

## Commit split

Each commit has exactly one purpose:

| Kind | Content | Message start |
| --- | --- | --- |
| structure | Refactoring only, tests pass, no behavior change | `refactor:` |
| behavior | A real change in what the code does | `fix:` or `feat:` |
| safety tests | New pinning tests only | `test:` |
| docs | Record files only | `docs:` |

Never put a structure change and a behavior change in the same commit.

## Before each commit

1. Show the files in scope, the kind and the message.
2. Ask for approval of this commit.
3. On approval, read `git diff HEAD -- '<file>'...`. If a file also holds an
   edit that is not yours, stop and ask. Otherwise commit only those paths:
   `git commit -m "<message>" -- '<file>'...`. Other files already staged stay
   out of the commit.
4. On refusal, leave the change uncommitted and add a next action to the
   plan: `- [ ] Commit <scope> (owner: <name>, due: <date>)`.

Example: you renamed symbols and changed nothing else, and the suite is green. Show a `refactor:` commit
with the renamed files and wait for approval.
