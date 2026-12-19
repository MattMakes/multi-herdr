# Worked examples

Each example shows what the agent does.

## First run

An order page for a bakery: roughly 4,000 weekly visits, 12 orders. The
`docs/` folder has no journey files.

The agent sends the seven intake questions in one message. With the
answers in hand, it presents a draft tracker in which all eight stages
are `pending`, plus any skip it suggests and why. The file is created only
once the user confirms.

## Returning session

In the tracker, stages 1 and 2 are `done`, stage 3 is `in-progress`, and
the rest are `pending`.

The agent opens the tracker plus the shared documents, writes a short
status of 3 to 5 lines, then asks where to continue. Intake is not
repeated.

## Request to drop the gate

The user wants to drop research and only polish the hero section.

The agent will not skip stage 1. It offers to postpone it, and explains
that hierarchy work, like every later stage, opens only after research
is finished.

## Type already fine

Intake reports body copy at 17 px, about 62 characters a line, line
height 1.6.

All three values fall inside the stage 4 targets, so the agent suggests a
skip and says why. The tracker shows `skipped: <reason>` only after the
user agrees, and the decision goes in the log.

## Adding to an existing design file

`docs/DESIGN.md` already has a brand colors section that a person wrote.
Stage 2 finishes and the user accepts its draft.

The agent reads the file and appends its rows under `Usability Issues`
(adding that heading at the end if absent). The brand colors section is
not touched.

## Small audience

Intake reports roughly 150 visits per week.

The agent estimates the sample size from the baseline conversion rate and
the smallest effect worth detecting, and finds that the test would run far
longer than the time available. It asks whether the user will rely on interviews, recordings and
expert review instead, logs the answer, and notes the evidence mode in
the tracker context.

## Wrapping up

No stage is left open. 3 backlog ideas carry top scores.

The agent drafts one test card per idea. Each card fixes its sample size
in advance and requires 95% confidence. After the user approves, the
agent moves the 3 ideas out of the backlog into `Test Cards` and marks
the tracker closed.
