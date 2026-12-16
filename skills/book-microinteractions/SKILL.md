---
name: book-microinteractions
description: Use when a single small interface interaction (a switch, a send button, a spinner, an inline validation error, a toast) needs a design, a critique or a score. Gives a 0-10 audit score, a four-part breakdown, a state map, timing values, accessibility needs and edge-case handling.
---

# Microinteractions

Based on the book Microinteractions by Dan Saffer. Our own skills and the
project's rules win when this book says something else. When this skill says
to ask for a fact, a fleet worker asks the orchestrator.

This skill helps you shape one contained interface moment: a switch, a send
button, a spinner, a pull-to-refresh, an inline error, a toast with undo. You
look at the moment through four lenses and give advice that a designer or
engineer can test.

1. **Start** — what sets the moment off, and how a person finds it.
2. **Rules** — the logic: what may happen, in what order, within what limits.
3. **Feedback** — how the moment tells the person what happened.
4. **Loops and modes** — how it behaves when repeated, over time, and in
   alternate states.

The skill gives advice only. It does not edit files, run programs or reach
the network by itself.

## What this skill touches

- **Reads**: material the user hands over or points to for review: a written
  description of the screen, an image or mockup of it, or the UI code itself. The skill needs them to
  see the interaction it judges.
- **Network**: none.
- **Writes**: none.
- **Programs**: none.

## Workflow

### 1. Pick the job

Match the request to one or more of these jobs:

| Request | Job | Detail |
|---|---|---|
| "Review / audit / score this control" | Audit | `references/audit.md` |
| "How should this start?" | Start design | `references/start-and-rules.md` |
| "What are the rules / states?" | Rules and state map | `references/start-and-rules.md` |
| "It feels dead / slow / noisy" | Feedback design | `references/feedback.md` |
| "It repeats / users get expert" | Loops and modes | `references/loops-modes-delight.md` |
| "Make it memorable / delightful" | Brand moment | `references/loops-modes-delight.md` |
| "It feels heavy" | Reduction | `references/loops-modes-delight.md` |
| "Show me how a X should work" | Worked pattern | `references/patterns.md` |

When the user only says "improve this", run the audit first, then give the
four-part breakdown.

### 2. Audit (when asked to review or score)

Answer the 8 yes/no checks in `references/audit.md` for the interaction.

- A check that you cannot answer from what the user gave is **unknown**. Ask
  for the missing fact. An unknown check never counts as a pass.
- Score = round(passes / 8 × 10). A fraction of exactly .5 goes up.
- Run the accessibility and hard-limit blockers in `references/audit.md`. A
  failed blocker caps the score at 4, an unknown one at 8.
- Name the band of the score (see `references/audit.md`).
- List every failed check, and give exactly 1 concrete fix for each one.

Every audit answer carries all three: the number out of 10, the list of
failing checks, and a single fix per failure.

### 3. Four-part breakdown

For a design or a critique, write the moment out in four parts:

- **Start**: who or what begins it, and how it is found.
- **Rules**: the goal in 1 sentence, the inputs, the path, the limits, what
  to do when it fails, and where it finishes.
- **Feedback**: what the person sees (and maybe hears or feels) at each step,
  with timing.
- **Loops and modes**: what changes with repeat use, any repeating cycle, and
  any alternate state.

Add, where they help:

- a state list and transition map that includes error, disabled and partial
  states;
- timing values and feedback strength;
- the accessibility adaptations from `references/feedback.md`;
- an edge-case table with a handling for each row
  (`references/start-and-rules.md`).

### 4. Give fixes that can be tested

State numbers (milliseconds, seconds, counts) and exact labels. Prefer "show
a pressed state at once and a spinner inside the button after 300 ms" over
"make it feel faster".

## Hard limits

These hold in every answer, audits included:

- Every action works by keyboard, and the control exposes its name and state.
- All feedback the interaction gives includes a visible change. Sound and
  vibration only add to it.
- A control with no visible element (a gesture, a sensor) always has a
  visible way to do the same thing.
- An error never throws away what the person typed or chose.
- Repeat-use changes never take away the core function, and the person can
  always get help back.
- Be honest and serve the person:
  - Never hide the control for a critical action.
  - Leaving must never be harder than joining.
  - Feedback must tell the truth.
  - A loop exists for the person's benefit, not to raise engagement.
  - Defaults favour the person.

Refuse and redirect in these cases:

- A request for a progress bar that is fake or only decorative, a pressure countdown or a
  misleading "done" figure: decline, and propose an indicator that reflects
  real progress.
- A default that is already ticked for marketing permission, a paid extra
  or sharing of data: flag it, and recommend that it starts unselected.
- A celebration that stops the person typing or moving on: require a way to
  skip it.
