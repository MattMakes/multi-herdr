# Feedback

Feedback tells people that the product received the action and what came of
it. It must be fast, clear and in proportion to the action.

## Response-time bands

These bands are unsourced rules of thumb.

| Delay | What people need |
|-------|------------------|
| Under about 0.1 s | An immediate visible change on the control itself (pressed state, character appears) |
| About 0.1 s to 1 s | A small cue that work is going on (button state, short spinner) |
| About 1 s to 10 s | A progress indicator |
| Over about 10 s | A progress indicator (a percentage or time estimate only when the work is measured, else indeterminate), the choice to keep working while it runs, and a notice when it ends |

Place each slow action in its band and check that the design gives what the
band needs.

## Prominence

- Match how loud the feedback is to how much the action matters. A saved
  draft needs a quiet mark. A failed payment needs a clear, persistent
  message.
- Missing feedback makes people repeat the action, or give up.
- Too much feedback (alerts and pop-ups for routine events) trains people to
  dismiss every message, including the important one.

## Checks

1. Does every action produce a visible result?
2. Does the result appear within its band?
3. Does a failure say so, at the place where people look?
4. Does the feedback show the new state, not only that "something happened"?
5. Is a background task's end announced?

## Worksheet

| Action | Typical delay | Band | Current feedback | Gap | Fix |
|--------|---------------|------|------------------|-----|-----|
