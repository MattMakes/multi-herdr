# Start, rules, state and edge cases

## Start

Two kinds of start:

- **Person-started**: typing, voice, tap, double tap, press-and-hold, pinch,
  swipe, drag.
- **System-started**: a clock time, a threshold crossed, new data arriving, a
  location, a change of state, an error, a period of inactivity.

A person-started control should make three things clear: that it is there,
the effect it has, and its present condition.

- Size and emphasis follow the stakes. A routine action gets a modest
  control. A weighty one is distinct and harder to hit by accident.
- The label names the result ("Subscribe", "Archive", "Send 3 files"), never
  a vague "OK", "Submit" or "Confirm".

### Starts with nothing to see

Gestures and sensor inputs have no visible element. Rule: the same action
must also be reachable through a visible control.

A hidden start is acceptable only as:

- a shortcut that speeds up experts,
- a harmless surprise,
- a gesture that is standard on the platform.

A hidden start is not acceptable when:

- it is the only way to do the action,
- it sits on the critical path of a first visit,
- the action destroys something.

To make it learnable: coach it once, reveal part of it (for example, let a
row slide a little to show the action beneath), show a hint after the person
hesitates for a while, and give undo for an accidental trigger.

## Visual states of a direct control

Base set: default, hover (only on devices with a pointer), pressed, disabled,
loading. Add selected, focus, success and error where the control has them.

| Change | Timing |
|---|---|
| Into pressed | at once |
| Into loading | at once |
| Into hover | 50 ms or less |
| Into success or error | about 200-400 ms |
| Into disabled | about 150 ms |

These timings are unsourced rules of thumb.

## Rules

1. Write the person's goal as 1 sentence.
2. List the fewest inputs that reach it.
3. Describe the shortest path.
4. Name the limits (constraints).
5. Say what happens on failure.
6. Describe the end state.

Fit the size of the rule set to how often the moment is used. Something used
dozens of times daily needs close to zero rules and no setup. A one-off setup step
can carry a complete set.

## State map

States: idle, in progress, cancel-pending, unknown, partial, success, error,
disabled.

Draw each move from one state to another. Include the retry, cancel,
dismiss and reset moves. Example for a send action:

```
idle --send--> in progress
in progress --ok--> success --timeout/dismiss--> idle
in progress --fail--> error --retry--> in progress
in progress --some ok--> partial --retry failed--> in progress
in progress --no answer--> unknown --reconcile--> success | error | partial
in progress --cancel--> cancel-pending --confirmed--> idle
cancel-pending --already committed--> success
cancel-pending --no answer--> unknown
error --edit--> idle
```

Lock and unlock change only whether input is accepted. The operation keeps
its state underneath, so unlocking returns to it and not to idle.

A timeout does not mean failure: the action may have committed. In `unknown`,
look up the operation by its ID before offering it again. Retry with the same
ID where the server deduplicates on it. Retry only items known to have failed.

For each piece of state, choose how long it lasts: this view only, this
session, every later session, or every device.

## Constraints

Prefer to make a wrong input impossible over rejecting it later:

- a calendar that lets you pick only allowed dates,
- the file size limit shown before upload,
- a name availability check while the person types.

Kinds of limit: range, format, character type, order of steps, dependency on
another field, quantity, time window.

Make each limit visible early, before anyone hits it: a "42 characters left" count,
an inline hint under the field.

## Error state

- Keep everything the person entered.
- Explain the problem in simple language, placed next to the field at fault.
- Offer a fix or another route.
- Check a field's format when focus leaves it. Check rules that span several
  fields at submit.

Choose one recovery pattern:

| Pattern | Use when |
|---|---|
| Fix in place | The input is wrong and the person can edit it. |
| Undo | The action happened and can be reversed. |
| Retry | The action is known not to have committed, or the server deduplicates the repeat. |
| Suggested correction | A likely typo ("Did you mean gmail.com?"). |
| Fallback route | The main path is unavailable. |
| Partial success + retry rest | A batch where some items failed. |

## Edge cases

Give a handling for each row that applies.

| Case | Typical handling |
|---|---|
| Empty data | Empty state that says why and offers the first action. |
| Zero count | Show "0" or hide the badge. Never show a blank badge. |
| Maximum value | Show the cap before it is hit. Block or explain at the cap. |
| Rapid repeat activation | Disable or debounce while busy, with 1 operation ID per intent; disabling alone cannot stop a second commit after a timeout. |
| Navigating away mid-action | Finish in the background or warn and keep the draft. |
| Slow connection | Progress feedback per the wait table. Allow cancel. |
| No connection | Queue or save locally, say so, retry when back. |
| Concurrent edit by someone else | Detect the conflict, show both, let the person choose. |
| Very long input | Wrap or truncate with a full view on request. Enforce the limit visibly. |
| Unusual characters | Accept Unicode, emoji and right-to-left text, or say what is not allowed. |
| Screen reader use | Announce state changes (see accessibility). |
| Keyboard only | Every step reachable with a visible focus ring. |

Boundary tests: 0, 1, max - 1, max, max + 1.
Timing tests: instant response, about 3 s, about 30 s.
