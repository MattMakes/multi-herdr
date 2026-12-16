# Review rules

What to check in each area, which criterion applies, and what fix to propose. Criterion numbers are WCAG 2.2.

## 1. Semantics, names and ARIA

- Report a `div`, `span` or similar non-semantic tag that listens for clicks and behaves like a control (2.1.1, 4.1.2).
  - An action becomes a native `<button type="button">`.
  - Navigation becomes `<a href="...">` with a real destination, so that open-in-new-tab and middle-click still work.
  - Accept a hand-made `role` only when the element can take focus (`tabindex="0"`) and handles the keys of that role (see the key model below). A `role="button"` needs Enter and Space. A `role="link"` needs Enter only.
  - Prefer removing ARIA over adding more. A native element with no ARIA beats a generic element with lots of it.
- Every button, link and custom control needs an accessible name (4.1.2). An icon-only button gets `aria-label` or visually hidden text, and its icon gets `aria-hidden="true"`.
- When a control shows visible text, its accessible name must contain that text (2.5.3).
- An `id` reference (`for`, `aria-labelledby`, `aria-describedby`, `aria-errormessage`, `aria-controls`) that points at an `id` that does not exist is a finding. The control then loses its name or description. Fix it by adding the target element or correcting the `id`.
- `aria-hidden="true"` on an element that contains something focusable is a finding (4.1.2). Remove the hiding, or add `inert` so the subtree also leaves the tab order.

## 2. Keyboard, focus and dialogs

### Focus indicator

- Rate `HIGH` (2.4.7) any `outline: none`, `outline: 0` or `outline-none` utility when nothing else shows where focus is.
- Recommend `:focus-visible` rather than `:focus`, so mouse clicks do not show the ring.
- Keep the browser default ring where you can. A custom ring uses the project's focus color token and needs at least 3:1 contrast against every color next to it, all the way around.
- In `forced-colors: active` mode, do not override system colors. Leave a transparent outline so a ring still appears.

### Sticky elements

- A pinned bar at the top or bottom that can hide the whole focused control breaks 2.4.11. Propose `scroll-padding-top` (or `-bottom`) set to that bar's height.

### Key model for custom widgets

Each widget has its own keys. Check the keys of the widget in front of you, not one model for all.

| Widget | Tab stops | Keys |
|---|---|---|
| button, menu button, accordion header | 1 each | Enter and Space activate. A menu button opens its menu. An accordion header shows or hides its panel. |
| link | 1 each | Enter follows it. Space is not required, and by default it scrolls the page. |
| checkbox, switch | 1 each | Space toggles. |
| tab list, radio group, listbox, menu, toolbar, tree | 1 for the whole group | Arrow keys move the current item. Use a roving `tabindex` (current item `0`, the rest `-1`) or `aria-activedescendant`. Enter or Space activates a tab or a menu item. |
| combobox | 1, the input | DOM focus stays in the input. Down Arrow opens the list or moves through it, and `aria-activedescendant` names the highlighted option. Enter accepts it. Escape closes the list. |
| modal dialog | 1 for each focusable control inside it | Tab and Shift+Tab move through the controls of the dialog and wrap inside it. Escape closes it. |

- Escape closes the most recently opened layer only.
- Any `tabindex` greater than 0 is a finding (2.4.3).

### Modal dialogs

- Prefer the native `<dialog>` opened with `showModal()`.
- For a custom modal, set `inert` on the page content outside it. Give the modal an accessible name (its heading through `aria-labelledby`, or `aria-label`), then `aria-modal="true"` and `role="dialog"`.
- On open, move focus into the dialog. For a destructive confirmation, focus the safest choice (for example Cancel).
- When it closes, put focus back on the trigger. When the trigger was removed, pick the closest parent region that makes sense.

### Client-side routing

- When a client-rendered app swaps views, set a fresh `document.title` and place focus on that view's `h1` or `main` element.
- History moves (back, forward) bring the old scroll offset back. Following a new link lands at the page top.

## 3. Forms, validation and errors

- Bind a label to every field in code: `<label for>`, an enclosing `<label>`, `aria-labelledby` or `aria-label`. Hint text in `placeholder` does not count (1.3.1, 4.1.2).
- Inputs that ask for personal details need a correct `autocomplete` value (1.3.5) and a `name` that says what they hold.
- Use the `type` and `inputmode` that open the right on-screen keyboard (`email`, `tel`, `numeric`).
- Never block paste.
- A checkbox or radio and its label text form 1 click target.

Validation and submit:

- A submit button that stays disabled until the form is valid is a review cue, not a finding by itself. Check whether each error the form detects is identified and described in text (3.3.1). Report a finding only when a detected error has no text. Otherwise recommend an enabled button that validates on submit, since a disabled button gives no reason and takes no focus.
- Trim values before validating.
- Mark each failing field with `aria-invalid="true"` and connect it to an inline message with `aria-describedby` or `aria-errormessage` (3.3.1).
- When submission fails, send focus to the earliest field with an error.
- An error shown only as a red border or red text is `HIGH` (1.4.1, 3.3.1). Add text, an icon or both.
- While the request runs, keep the button label, add a busy indicator, set `aria-disabled="true"` instead of `disabled` so focus stays on it, and ignore repeat clicks.
- Announce success through a polite status region.

## 4. Announcements of dynamic content

For content that changes while focus stays put, take the first option that fits:

1. Focus moves to the new content: nothing else to do.
2. The update concerns a single control: reference it from that control through `aria-describedby`.
3. The change is not urgent: write it into a `role="status"` region. That region must already be in the page, empty, before the text goes in.
4. The change is urgent and belongs to no control: use `role="alert"`.

- A toast must not steal focus.
- A success message in an assertive region or an alert is a finding (4.1.3). Use a polite status.
- Screen readers often ignore a live region whose text arrives in the same insert as the region itself. Mount it blank first.

## 5. Text alternatives

| Image kind | Alternative |
|---|---|
| decoration | `alt=""` (present, empty) |
| carries information | what it means |
| inside a link or button | the action or the destination |
| picture of text | the same text |
| chart | a short summary, with the full data in a table or text close by |

- An `img` with no `alt` attribute at all is a finding (1.1.1).
- Inline SVG used as an icon gets `aria-hidden="true"` when the control already has a name, or `role="img"` plus a name when it stands alone.

## 6. Targets and pointer gestures

- Under 2.5.8 (level AA) a target must measure 24 x 24 CSS px or more.
- Rule out every 2.5.8 exemption before you flag an undersized target:
  - spacing: a 24 px circle centered on each target overlaps no other target or its circle
  - an equivalent control elsewhere on the page meets the size
  - the target sits inside a sentence or a block of text
  - the size comes from the browser and the author did not change it
  - the specific presentation is essential or legally required
- The 44 x 44 CSS px of 2.5.5 (level AAA) is worth reaching if the layout allows. Falling short of it earns a suggestion, not a finding.
- An enlarged hit area must not cover a neighbouring target.
- A decorative overlay above a control must have `pointer-events: none`.
- Anything done by dragging must also work with plain clicks or taps (2.5.7), for example a per-item "Move to" menu, and from the keyboard as well.
- Pinches, swipes along a path and other multi-finger moves also need a one-tap or one-click equivalent (2.5.1).

## 7. Motion, flashing and timing

- Gate each animation on the `no-preference` value of the `prefers-reduced-motion` media query, so motion runs only for visitors who have not requested less.
- If the visitor asks for less motion:
  - slides and zooms become cross-fades or no animation
  - parallax and autoplay stop
  - spinners and brief functional feedback may stay
- 2.2.2 treats 2 kinds of content differently. Both apply only to content that starts by itself and shows in parallel with other content:
  - Moving, blinking or scrolling content that lasts more than 5 seconds needs a control to pause, stop or hide it. Movement that ends within 5 seconds passes 2.2.2.
  - Auto-updating information, such as a news feed, a price ticker or a refreshing count, needs a control to pause, stop or hide it, or to set how often it updates. The 5-second limit does not apply to it.
  - Neither part applies when the movement or the update is essential to the activity, for example a loading animation shown while no interaction is possible. Neither part applies to content that is the only thing on the page.
- Keep a toast that shows an error or holds a button until the visitor closes it.
- A toast that times out stays at least 5 seconds, and its timer pauses on hover and on focus. The 5 seconds are this skill's default: WCAG sets no toast duration.

## 8. Zoom and reflow

- Text stays usable at 200% text size (1.4.4).
- At 320 CSS px width the page scrolls in 1 direction only, except for content that is truly 2-dimensional, such as maps, data tables and diagrams (1.4.10).
- Text containers use `min-height`, not a fixed `height`, so larger text does not get cut off.
- A viewport meta tag with `user-scalable=no` or a `maximum-scale` below 2 is a finding (1.4.4).

## 9. Color and contrast

- Never let hue be the only signal. Pair it with words, a symbol or underlining (1.4.1).
- Say which contrast threshold applies:
  - 4.5:1 for normal text (1.4.3)
  - 3:1 for large text: 24 CSS px and up, or bold at 18.67 CSS px and up (1.4.3)
  - 3:1 for control borders, state indicators and meaningful graphics (1.4.11)
  - no minimum for logos and disabled controls
- Report the failing color pair and its criterion. Change colors only if the user asked for fixes.

## Final-pass list

Search the scope for each of these before you finish. The local checker covers each row marked with its rule id.

| Pattern | Criterion | Checker rule |
|---|---|---|
| outline removed and no replacement focus style | 2.4.7 | `focus-outline` |
| click handler on a generic element | 2.1.1 | `click-generic` |
| custom button or tab role with no key handler | 2.1.1 | `role-no-keys` |
| `tabindex` above 0 | 2.4.3 | `tabindex-positive` |
| submit disabled until the form is valid (cue: check that detected errors have text) | 3.3.1 | `submit-disabled` |
| status region created at the same time as its text | 4.1.3 | `live-region-with-text` |
| success message announced assertively | 4.1.3 | `assertive-success` |
| `img` with no `alt` attribute | 1.1.1 | `img-no-alt` |
| accessible name that leaves out the visible label | 2.5.3 | `label-not-in-name` |
| control nested under an `aria-hidden` parent | 4.1.2 | `hidden-focusable` |
| viewport setting that blocks zoom | 1.4.4 | `viewport-zoom-lock` |
| tooltip attached to an element with the `disabled` attribute | 2.1.1 | `tooltip-on-disabled` |
| drag with no button alternative | 2.5.7 | `drag-only` |
| control with no accessible name | 4.1.2 | `no-name` |
| field with no programmatic label | 1.3.1 | `input-no-label` |
| `id` reference to an element that does not exist | 1.3.1 | `missing-id-ref` |

## Manual keyboard and screen-reader session

Use this list only when the user has authorized a browser tool.

1. Start at the top of the page. Press Tab through the whole flow. Note each stop, its order and whether its focus ring is clearly visible.
2. At each control, read the role and name the browser computes. Compare the name with the visible label.
3. Open and close each dialog and menu with the keyboard only. Check where focus lands each time.
4. Submit each form empty, then with 1 bad value. Check focus, error text and announcements.
5. Turn on reduced motion. Reload and check that the motion stops or becomes a fade.
6. Zoom text to 200%, then resize the window to 320 CSS px. Look for cut-off or overlapping content and for sideways scrolling.
7. Run the local checker on the same files.

Write every step you could not do as `Not verified`.
