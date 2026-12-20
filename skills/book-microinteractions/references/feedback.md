# Feedback

The durations and wait bands in this file are unsourced rules of thumb.

## Choose the smallest signal that works

Change the control the person touched before you add a separate message. A
button that turns into "Saved ✓" beats a toast in the corner.

Five strengths, from lightest to heaviest:

| Event | Feedback | Duration |
|---|---|---|
| Pointer hover | A subtle visual shift | while hovered |
| Tap or toggle | A clear change on the control | about 100-300 ms |
| Save or send | A short status label | 1-3 s |
| Purchase or delete | A confirmation the person can dismiss, with undo only if the action can be reversed; recovery stays available afterwards | 3-5 s |
| Failure | A prominent message | until the person acknowledges it |

## Waiting

| Expected wait | Show |
|---|---|
| Under about 0.3 s | Nothing extra |
| 0.3-1 s | A small spinner inline |
| 1-5 s | A placeholder of the layout (skeleton) or a spinner |
| 5-30 s | A progress bar |
| Over 30 s | A progress bar, and an option to leave and be notified at the end |
| Unknown | An indeterminate spinner with text that says what is happening |

A bar is determinate, with percent done and time left, only when the work is
measured. A duration estimate alone is not progress: show an indeterminate bar
and text. A bar never goes back.

Example, a video export of about 45 s with measurable progress: a real bar
that shows percent done and time left, a "notify me when done" choice so the
person can leave, and on failure the bar stops where it was and shows the
error, with a Retry action once the export is known to have failed.

## Optimistic success (before the server answers)

Allowed only when all three hold:

- the action nearly always succeeds,
- it can be rolled back without confusing anyone,
- little is at stake.

If the server then fails, roll the display back and show a brief error.

Never do this for payments, deletions, actions that cannot be undone, or
actions that fail often. Example: "Transfer sent" for a money transfer must
wait. Show a loading state, then success only after the server confirms.

## Sound and vibration

- Only in addition to a visual change, never instead of one.
- Sounds: short, quiet, wordless. Success and error sound different. Each
  type of event always uses the same sound.
- The person can switch sound off.
- Vibration strength follows how much the event matters.
- Respect the system setting that turns vibration off.
- Routine success needs no sound.

## Overload

When an interface produces many notices or animations:

- merge repeats into one summary ("12 photos uploaded", not 12 notices),
- batch minor events,
- put every event type into 1 of 3 tiers:

| Tier | Example events | Treatment |
|---|---|---|
| Quiet | routine success, background sync | inline change or nothing, no sound |
| Notable | item saved, message sent | short status label |
| Urgent | failure, payment, data loss risk | prominent, stays until acknowledged |

Cut feedback further during fast bulk actions, when the app is not in
front, and for a person who asked for fewer notices.

## Accessibility

- Never show state with color alone. Add an icon, text or shape.
- Screen readers hear state changes politely. Use assertive only for updates
  that cannot wait, such as imminent data loss.
- Offer a reduced-motion version in which state changes are instant.
- Sound is never the only signal.
- Keyboard focus stays visible.
- A determinate progress bar tells assistive technology the present, lowest
  and highest values. An indeterminate one omits `aria-valuenow`.
