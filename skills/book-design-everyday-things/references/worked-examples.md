# Worked examples

## 1. Score with 2 failed checks

Design: a notes app. "New note" is a bare plus-shaped glyph in a corner with
no label. When sync fails, nothing appears.

```
Score: 6/10
Failed checks: what to do next (check 1), what just happened (check 2)
Unknown checks: none

Problems and fixes (largest impact first):
1. Sync failure shows no message | principle: feedback | fix: show an error banner
   at the note with a Retry button, and keep the note marked "not synced"
2. Creating a note is hidden behind an unlabeled glyph | principle:
   signifiers | fix: a labeled "New note" button in the main toolbar
```

Evidence for the other checks:

- Check 3 holds: deleted notes go to a trash, Undo reverses edits, and a
  failed sync keeps the note on the device.
- Check 4 is `n/a`: no control acts on a set of targets.
- Check 5 holds: "Delete" and "Share" are disabled while no note is
  selected, and the note body accepts any text.

With no facts on undo or sync, check 3 would be `unknown`: a trash shows
recovery from deletion only.

## 2. Arbitrary, unlabeled mapping

Design: a lecture hall has 8 light zones in 2 rows of 4. The wall panel has
8 identical switches in 1 line, with no labels.

- Mapping fails: the layout is arbitrary and unlabeled. This fails whatever
  the other factor ratings are.
- Fix (best): a panel with 2 rows of 4 switches arranged like the zones, or
  a floor plan of the hall with a switch on each zone.
- Fix (fallback): a label on each switch naming its zone.

## 3. Wrong conceptual model

Design: an oven with a single temperature knob. People set it to the top
value to preheat faster, then burn the food.

- The user's model: the knob sets how hard the oven works.
- The real behavior: the heater runs at full power until it reaches the set
  value. A higher setting does not heat faster, it only ends hotter.
- Cause: the product shows only the setting, not the state.
- Fix: show the current temperature, the set temperature and the time left
  until ready.

## 4. Action slip

Design: in a mail client, "Archive" and "Delete" sit side by side with the
same size and color. A person meant to archive and deleted.

- Type: action slip. The goal was right. The finger landed on the
  look-alike button beside the one the person wanted.
- Fix: move Delete away from Archive and give it a distinct, cautionary
  style. Send deleted mail to a trash, and show an Undo notice for a few
  seconds.

## 5. Long wait

Design: generating a payroll file takes about 30 seconds. The button just
stays as it was.

- Band: over 10 s, the long-wait band.
- Fix: a progress indicator, with a percentage or time left only if the job
  reports measured work, else an indeterminate one. Add the choice to keep
  working while it runs, and a notice when the file is ready.

## 6. Seven-stage walkthrough (outline)

Task: reserve a parking space in a company app.

| # | Stage | The person's question | Helps | Hinders | Severity | Fix |
|---|-------|-----------------------|-------|---------|----------|-----|
| 1 | Goal | I want a space for tomorrow | home screen names the feature | none | none | none |
| 2 | Plan | Where do I book? | "Book" tab | none | none | none |
| 3 | Specify | Which date and zone? | date picker | zones shown as codes | medium | show zone names on a map |
| 4 | Perform | How do I confirm? | big confirm button | none | none | none |
| 5 | Perceive | Did it go through? | none | screen returns to start with no message | high | show a confirmation screen |
| 6 | Interpret | What did I get? | none | space number not shown | high | show space number and zone |
| 7 | Compare | Is it what I asked for? | none | no booking list | medium | add "My bookings" with details |

Weakest stage: 5, perceive. Weaker side: checking (stages 5 to 7).
