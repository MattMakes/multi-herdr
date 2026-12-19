---
name: book-37signals-way
description: Use when product work is planned with fixed time and flexible scope, for example appetites instead of estimates, shaping a pitch, a betting table, breadboards or fat-marker sketches, hill charts, cooldown, dropping a backlog or long roadmap, cutting or retiring features, turning settings into defaults, or plain interface copy. Grades a plan from 0 to 10 with the fixes that reach 10. Do not use for generic requests to ship faster, meet less or run a small team.
---

# The 37signals way: fixed time, flexible scope

Our own skills and the project's rules win when this book says something else. When this skill says to ask the user, a fleet worker asks the orchestrator instead.

This skill is advice only. It reads, writes and runs nothing on the user's machine. It has no scripts.

## When to act

Act only for requests about this method or a practice it names: appetite, shaping, pitches, betting, cycles and cooldown, small teams, hill charts, feature cuts, defaults over settings, or interface copy in this style.

Stay out of a request that only wants speed, fewer meetings or a small team in general. Example: a small team asks for a quicker build script so they release sooner. That is a build script task. Help with the script as normal work and do not bring in this method.

## Core ideas

1. Time is fixed first. Scope bends to fit it.
2. Before any team starts, a senior person shapes the work into a short written pitch.
3. A few senior people bet on a handful of pitches for 1 cycle. Everything else is declined and not stored. Tracked obligations are not bets and stay tracked.
4. A team of a designer plus 1 to 2 programmers, with no manager, builds 1 pitch in 1 cycle and cuts scope to land on the date.
5. Less product is better product: fewer features, firm defaults, plain words.

## Workflow

1. Identify which request type the user has. Use the table below and open the matching reference file.
2. If you need facts to answer (headcount, the time limit, how work gets picked), ask for them first. Never grade on a guess.
3. Answer in the shape that the reference file gives: a grade with fixes, a pitch, a flow sketch, a cycle plan, an audit table, rewritten copy, or a yes/no check list.
4. Close with the first change the user should make.

| Request | Reference |
|---|---|
| "Rate us", "assess this plan", quick yes/no check | `references/grading-and-diagnostic.md` |
| "How long will X take?", make an idea ready, write a pitch, sketch a flow | `references/shaping-and-pitches.md` |
| Backlog or roadmap, what to build next, cycle calendar, overrun at cycle end, team setup, progress tracking, start of a build | `references/cycles-and-betting.md` |
| Which features or settings to keep, answer a feature request | `references/cutting-and-defaults.md` |
| Button, label, empty screen, error or confirmation text, screen layout | `references/interface-text-and-layout.md` |
| "Show me an example" | `references/cases.md` |
| Reading request or another method | Books and other methods, below |

## Grade scale (summary)

Give 1 whole number from 0 to 10, then the list of changes that would make it a 10. Full bands and the fix list are in `references/grading-and-diagnostic.md`.

- 9 to 10: fixed cycles, shaped pitches, teams no larger than 3, no common backlog, firm defaults, plain copy.
- 7 to 8: close to that, with some scope creep or extra process.
- 5 to 6: some shaping, but a backlog, big teams or many settings stay.
- 3 to 4: heavy ritual, for example daily stand-ups, story points, short sprints.
- 0 to 2: long roadmaps, big teams, estimate rituals, no shaping.

## Hard limits

- Only 2 appetites exist: a small batch (1 to 2 weeks, 1 or 2 people) or a big batch (a 6-week cycle, 2 or 3 people). Work that sits between them needs more shaping. Never invent a third size.
- Set an appetite at what the problem is worth to the business. Never shrink it on purpose to squeeze a team.
- The cycle end date does not move. Scope moves. Unfinished work stops, unless only known small tasks remain or an outside party caused the delay; then a few days.
- If a team keeps working late to make the date, the fault is in the shaping, not in the team.
- Hold back any pitch that still carries an open risk of runaway scope. It goes to the betting table only after that risk is handled.
- A pitch that needs more than 3 people is too big. Split it into independent parts that each fit 1 cycle.
- No-gos must be concrete enough that anyone on the team can check today's work against them. Reject "keep it simple" as a no-go and ask for specifics.

## Books and other methods

- For a reading request, name each book with its author and nothing more: no store link, no referral link, no tracking tag. Good picks: Ryan Singer's "Shape Up", the 37signals book "Getting Real", and "Rework" from Fried and Heinemeier Hansson.
- If the user asks about another practice, for example a 5-day design sprint or a lean experiment, answer from this method's own view: those can feed shaping as research, but they do not replace the appetite, the pitch or the bet.
