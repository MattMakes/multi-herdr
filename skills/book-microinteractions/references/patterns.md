# Worked patterns

Each pattern uses the four parts (start, rules, feedback, loops and modes),
then the state list, timing, accessibility notes and edge cases. The timings
are unsourced rules of thumb.

## Form submission

- **Start**: a primary button labelled with the result ("Create account").
  Enter in the last field also submits.
- **Rules**: goal "the person's data is stored once". Check each field's
  format on blur. Check cross-field rules on submit. One request per press.
- **Feedback**: pressed at once. Loading inside the button at once, button
  disabled. Success: the button reads "Account created ✓" or the next screen
  opens. Error: message beside each faulty field, focus moves to the first.
- **Loops and modes**: remember the draft for the session. Shorter hints for
  returning people.
- **States**: idle, in progress, error, success, partial (some fields saved),
  disabled (required fields empty, with a reason shown).
- **Accessibility**: errors announced at once. Labels tied to inputs. Error
  text not red alone.
- **Edge cases**: double press (ignored while busy), offline (keep input,
  offer retry), navigating away (keep the draft), server timeout at 30 s
  (keep input, retry).

## Binary switch

- **Start**: a visible switch with a text label that names the setting.
- **Rules**: the change applies at once. No separate Save. When the change
  is costly, ask first or offer undo.
- **Feedback**: thumb moves in about 100-200 ms. On and off differ by
  position and text or icon, not only color. If the server rejects the
  change, return the switch and show a short error.
- **Loops and modes**: none. A switch is not a mode for other controls.
- **States**: off, on, pending (server not yet confirmed), disabled (with a
  reason), error.
- **Accessibility**: role switch, the checked state exposed. Space toggles
  it. Reduced motion jumps the thumb.
- **Edge cases**: fast repeated toggles (last state wins, one request),
  offline (queue or revert with a message).

## Pull-down to refresh

- **Start**: pull down at the top of a list. Also a visible refresh control
  or menu item, because the gesture is hidden.
- **Rules**: refresh fires when the pull passes a threshold. A shorter pull
  springs back.
- **Feedback**: an indicator follows the finger and shows when the
  threshold is reached, with no delay. A short pull springs back in about
  200-300 ms. A spinner while loading. New items appear at the top, with a
  short "Updated" label or "No new items" for 1-3 s.
- **Loops and modes**: may sit beside an open auto-refresh loop. Show the
  last update time quietly.
- **States**: idle, pulling, armed, refreshing, done, error.
- **Accessibility**: the visible refresh control works with keyboard and
  screen reader. Announce "Updated" politely.
- **Edge cases**: offline (say so, keep old items), pull while refreshing
  (ignore), empty list (empty state still supports refresh).

## Loading states: placeholders and progress bars

- **Start**: system-started when data or work is requested.
- **Rules**: choose the indicator from the wait table in `feedback.md`.
- **Feedback**: placeholder layout (skeleton) that matches the final layout
  for 1-5 s waits. A true progress bar for 5-30 s. Over 30 s add percent
  done, time left and a "notify me" choice.
- **Loops and modes**: a closed loop. Show completion. Allow cancel.
- **States**: idle, loading, loaded, partial, error, cancelled.
- **Accessibility**: progress exposes current, minimum and maximum values.
  The skeleton is hidden from screen readers and a status is announced
  instead. No shimmer in reduced motion.
- **Edge cases**: very fast load (show nothing under 0.3 s, avoid a flash),
  stall (keep the bar where it is, say so), failure (stop the bar where it
  is, show Retry).

## Transient notice with undo

- **Start**: system-started after an action that can be reversed (archive,
  delete to trash, move).
- **Rules**: the action happens at once. Undo reverses it during the notice
  window. One notice at a time. Merge repeats ("3 messages archived").
- **Feedback**: shows for 3-5 s, longer when it holds an action. It pauses
  while hovered or focused. It can be dismissed.
- **Loops and modes**: none.
- **States**: hidden, shown, undone, expired.
- **Accessibility**: announced politely. The Undo button is reachable by
  keyboard before the notice ends. Offer a setting for a longer time.
- **Edge cases**: a second action during the notice (merge or queue), the
  person navigates away (keep undo reachable for a short time), offline
  undo (queue it).
