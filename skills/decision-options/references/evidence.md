# Evidence guide

Look first, think second. For each source kind, ask "does this bear on the
question?" If yes, read it. If no, skip it without comment. If yes but you
cannot get at it, report the gap.

## Code

- Find the files and functions the decision is about, then the places that
  call them.
- Note how many call sites a change would reach, and whether tests cover them.
- Note existing patterns the project already uses for similar problems; an
  option that follows a pattern is usually cheaper than a novel one.

## Data

"Data" means anything recorded that shows how the problem behaves: log files,
metrics exports, database dumps or samples, fixtures, error reports, benchmark
output.

- How often does the problem occur? How large is the affected set?
- Is there a sample that reproduces it?

## Issues

- Read tickets on the topic if the project stores them where you can read
  them, or if the requester pasted them.
- Look for earlier attempts, rejected ideas and stated constraints.
- A tracker that lives on a remote service you have no access to counts as
  out of reach. Say so; do not go looking for a way in.

## History

Read-only `git` queries only. Useful questions:

- When did the affected lines last change, and what did the commit message
  say?
- Was a similar fix tried and reverted?
- How often does this area change? A busy area raises the cost of a large
  rewrite.

If the folder is not a repository, history is unavailable. Report that.

## Reporting gaps

One line per missing kind is enough, for example:

```
- History: not available (this folder is not a git repository)
- Issues: not available (no tracker reachable from this session)
```

Never write a sentence that sounds like a finding unless you read the thing
it describes.

## Rating help

Effort:

| Tag | Rough meaning |
| --- | --- |
| Easy | Small, local change; little to test; hours |
| Medium | Several files or a new piece; needs real testing; days |
| Hard | Redesign, migration or cross-cutting change; high test burden |

Door:

| Tag | Ask yourself |
| --- | --- |
| one-way door | Would undoing this lose data, break outside users, or need a restore from backup? |
| two-way door | Could a revert or a config flip put things back? |
