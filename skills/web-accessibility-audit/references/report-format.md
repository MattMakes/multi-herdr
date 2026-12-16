# Report format

Write the report in Markdown, in this order.

## 1. Scope

1 line: the files, components or pages reviewed, and the mode (review or fix).

## 2. Findings

1 heading for each WCAG principle that has findings: Perceivable, Operable, Understandable, Robust. Leave out a principle with no findings.

Inside each heading, 1 table. Sort its rows `HIGH`, then `MEDIUM`, then `LOW`.

| Severity | Location | Before | After | Why |
|---|---|---|---|---|

- Merge repeats: a single underlying defect gets a single row, and its Location cell carries each `file:line` where that defect shows up.
- Before: the current code, short.
- After: the proposed code, short.
- Why: the criterion number and the effect on a real user.

Example row:

| Severity | Location | Before | After | Why |
|---|---|---|---|---|
| HIGH | `src/Notice.tsx:14` | `<button onClick={close}><XIcon /></button>` | `<button aria-label="Dismiss notification" onClick={close}><XIcon aria-hidden="true" /></button>` | 4.1.2. A screen reader announces only "button", so the user cannot tell what it does. |

## 3. Recommendations

A plain list of improvements that are not findings (AAA items, comfort target sizes, authoring habits). No severity.

## 4. Outside this skill

Failures whose fix is a palette, type scale, spacing or copy decision. Give the criterion and say that the fix is outside this skill. Name no other skill.

## 5. Verification

1 line per check, each marked done or `Not verified`. Include:

- local checker run (and the files it reported as not checked)
- each source check done
- each rendered or runtime check, usually `Not verified` without a browser tool

Add this sentence: "Source review and a static scan do not establish WCAG conformance."

## 6. Verdict

- `Block`: at least 1 `HIGH` finding is open.
- `Approve`: no `HIGH` finding is open. Remaining `MEDIUM` and `LOW` rows are open work.
- No findings at all: "No actionable accessibility findings." Keep sections 5 and 6.

## Expected outcomes for common cases

| Case | Expected result |
|---|---|
| Notice panel whose X glyph button carries no label | 1 `HIGH` row citing 4.1.2: give the button a label like "Dismiss notification" and set `aria-hidden` on the glyph. Verdict `Block`. |
| Newsletter Join button disabled until the email is valid, error shown only as a red border | 1 `HIGH` row under 1.4.1 and 3.3.1: the detected error has no text. Fix: an inline message linked to the field, focus on the first invalid field. Recommend, without a severity, an enabled button that validates on submit. |
| Join button disabled until the email is valid, with a visible error message linked to the field | No finding from the disabled button, because the error is described in text. Recommend, without a severity, an enabled button that validates on submit. |
| Plain settings page: labelled fields, a focus ring, no animation, and no browser tool at hand | "No actionable accessibility findings.", the source checks listed, each rendered check `Not verified`, no conformance claim. |
| Kanban cards that change column by dragging alone | Finding under 2.5.7: give every card a "Move to" menu, and let keyboard users make that move too. |
| Toolbar icons 20 px square, with 6 px between them | Passes AA because 2.5.8 lets enough spacing stand in for size. Suggest, without a severity, growing them toward the 44 CSS px of 2.5.5 (AAA) if the layout allows. |
| "Saved" toast inserted with its text into an assertive region, gone after 2 seconds | Findings: mount an empty `role="status"` container ahead of time and write the text into it later, show the toast 5 seconds or more and freeze its timer while hovered or focused, and leave focus where it was. |
| Fix request: a carousel rotates on a 4 s timer, has no pause button, and keeps sliding when reduced motion is on | Change the code using the styling tools the project already has: add an on-screen pause button, wrap the sliding in `prefers-reduced-motion: no-preference`, and fall back to a fade or a still frame for everyone else. Touch only the carousel's files. |
| Phone field whose `aria-describedby` names an `id` that is not in the page | Finding: the field has no description. Fix: add the error element with that `id` or correct the reference. |
