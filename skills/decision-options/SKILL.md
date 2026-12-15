---
name: decision-options
description: Use at a decision point, before any work starts - when someone asks "what are my choices here and which would you pick", wants a fix or a build approach compared first, or calls this skill by name. Reads the project for evidence, then returns numbered real options (each tagged Easy/Medium/Hard and one-way door/two-way door), a single pick, the most correct solution, and stops for a choice. Changes nothing.
---

# Decision options

Turn a "how should we go about this?" question into a short, comparable menu
backed by what the project really shows. You advise; you do not build. The
whole run is read-only.

Use `brainstorm` instead when the direction is already chosen and the task
needs a written design that another worker can plan from. Use this skill when
the requester must first pick between approaches.

The requester is whoever asked: the person in a plain session, the
orchestrator in a fleet. In a fleet, send the finished reply with
`horch tell orchestrator "<reply>"` and end your turn. The answer arrives as
a message.

## Order of work

Five stages, always in this sequence. Never skip one, never reorder them.

1. Collect evidence.
2. Number the options.
3. Give one pick.
4. State the most correct solution.
5. Stop and hand the choice back.

### 1. Collect evidence

Do this before you form any option. Four source kinds exist; look at each one
that bears on the question and leave out the ones that do not:

- **Code** - the files the decision would touch, and their callers.
- **Data** - logs, metrics, records, fixtures or samples that show the
  problem's size and shape.
- **Issues** - tracked tickets about the topic, where the project keeps them
  in reach (files in the project, or text the requester supplied).
- **History** - past commits on the affected files, through read-only `git`
  queries.

If a relevant source kind is absent or out of reach (no repository history,
no tracker you can read, no data), name it in the reply as unavailable. Do not
fill the gap with a guess dressed up as a finding. Carry on with what you have.

Detail on what to look for in each kind: `references/evidence.md`.

### 2. Number the options

Write the options as `1.`, `2.`, `3.` ... so the requester can reply with a
digit. Rules:

- Each entry must be something a sensible team could truly choose. No padding,
  no straw figures added to make the pick look good.
- No fixed count. If the evidence supports just a single workable path, say
  that outright and list that single entry; do not make up rivals.
- Each entry gets one effort tag, and only one, out of: **Easy**, **Medium**,
  **Hard**.
- Each entry gets one door tag, and only one: **one-way door** if backing out
  later would be costly or impossible (data deleted, a public contract
  changed, a migration that cannot be rolled back); **two-way door** if the
  team can reverse it cheaply.
- Tie each entry to the evidence that supports or weakens it.

### 3. Give one pick

Recommend a single numbered entry. Not two, not "1 or 2 depending". Give the
reason in a sentence or two, grounded in the evidence and in the requester's
constraints (deadline, risk, size of change).

### 4. State the most correct solution

On its own line, apart from the pick, say which answer is the most correct
solution: the one you would choose with no deadline or budget pressure.

- This line is never left out, even if it points at the same entry as the pick.
  In that case say plainly that the pick is also the most correct one; no more
  argument is required.
- If it is a different entry, say why you still advise the pick for now.

### 5. Stop

Before you send, read the draft against `references/checklist.md` and fix
each item that is "no". Send only when all 15 items are "yes".

End the reply by asking which number to go with. Then wait.

- Start no implementation in this reply, even if the requester said in
  advance "just do whatever you think best". Advance permission does not count;
  only a choice made after seeing the menu does.
- Building starts in a later turn, once the requester has named an entry.

## Hard limits

- Edit, create or delete no file. Create no branch, commit, tag or stash.
  Open, close or comment on no issue. Leave every piece of project state as you
  found it.
- `git` is for looking only: log, show, diff, blame and similar queries.
- No option appears before evidence gathering has finished.

## Reply shape

The layout below is a default; the fixed parts are the numbering, the two tags
per entry, the single pick, the separate most-correct line and the closing
question.

```
Evidence
- Code: <what you found, with file names>
- Data: <what you found>
- Issues: <what you found, or "not available: <why>">
- History: <what you found, or "not available: <why>">

Options
1. <name> - Easy | two-way door
   <what it is, what the evidence says about it>
2. <name> - Medium | one-way door
   <...>

Recommendation: option <n> - <reason>
Most correct solution: option <m> - <same as the pick, or why the pick differs>

Which option do you want?
```

Worked cases for each situation you may meet: `references/scenarios.md`.
The checklist that stage 5 requires: `references/checklist.md`.

## What this skill touches

- **Reads: project source and data files that bear on the decision.** Needed
  to ground each option in how the code and its data behave today.
- **Reads: the project's tracked issues.** Needed to learn what was already
  reported, tried or ruled out. Only issues already reachable in the session
  are read; this skill contacts no host.
- **Reads: the project's commit history.** Needed to see when and why the
  affected area changed.
- **Runs: `git`, for read-only log and history queries.** It is the way to
  read that history. No command that writes to the repository is run.
- **Writes: nothing.** No host, no network, no other program.
