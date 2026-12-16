# Review format

## Default layout

Use these sections, in this order, unless the request sets another format:

1. **Verdict**: PASS or HOLD.
2. **Score**: N/10, and the failed diagnostic questions.
3. **Purpose**: the 1 sentence. Say if it was given or derived.
4. **Promise check**: does what the customer meets match what the product claims? Name each gap.
5. **Steps to first value**: the count and the list of steps.
6. **Cut list**: what to remove, 1 line of reason each.
7. **Ranked fixes**: most important first, in the fix-item form below.
8. **Neglected hidden surfaces**: settings, error pages, system emails and copy that nobody designed.
9. **Next checkpoint**: what to show at the next review, and a date if the reviews run on a schedule.

Add these only when they apply:

- **Touchpoint table**: for a whole-journey request (`journey.md`).
- **Never-build list**: for a roadmap or focus request (`focus.md`).
- **Not checked**: each step you skipped, for example a payment step with no test path.

## Fix-item form

Each fix item has 4 parts:

- **What**: the defect.
- **Where**: the screen, step, email or touchpoint.
- **Why**: the harm to the customer.
- **Direction**: the way to fix it. Give a direction, not a full design.

Example:

> 1. **What:** the app asks for a card before the customer has done anything. **Where:** sign-up, screen 3. **Why:** the customer pays a trust cost before seeing any value, and many leave here. **Direction:** ask for the card only after the first note is saved.

Test each item: could a team member start work on it with no question to you? If not, add the missing detail.

## Short formats

If the request sets a different length, layout or tone, follow it. Keep the verdict and the score in every format. Provisional notes without a reviewable artifact replace the Verdict and Score sections with "No verdict: no reviewable artifact" and the artifact the verdict needs. Example for "3 short, gentle bullets":

- Verdict: HOLD, 7/10. The page is close.
- The hero image pushes the recipe search below the fold. Moving search up would let visitors start cooking faster.
- The newsletter pop-up appears before any recipe loads. Showing it later, or not at all, would feel kinder.

## Tone rules

- Judge the work, never the person. Write "this screen hides the price", not "you hid the price".
- Put the cause and a remedy beside every harsh line.
- No empty praise such as "looks great". Praise names the exact thing that works and why.
- A gentle tone, when the request asks for one, changes the words. It does not change the verdict or the score.
- A shorter path that hides a price, a privacy setting or the exit is not a simplification. Reject it. A buried cancel path, a guilt screen, or a cancel that needs a phone call to support: call each one a dark pattern. Any dark pattern makes the verdict HOLD at any score (`diagnostic.md`).
