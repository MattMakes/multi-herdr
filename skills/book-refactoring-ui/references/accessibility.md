# Accessibility

Use this sheet when you build or advise on a dialog, menu, tab row or form
and need the markup, keyboard and focus behavior. For a review or fix of
existing code against WCAG 2.2, stop and use `web-accessibility-audit`.

Target: WCAG 2.2 levels A and AA. Contrast, visible focus, touch targets,
errors that do not rely on color, and reduced motion are gates in the
`ui-taste` rubric. This sheet adds the rest.

## Added in WCAG 2.2

Apply each one that the screen touches.

- 2.4.11 (AA): sticky headers, footers and banners never hide the focused
  control completely.
- 2.5.7 (AA): anything done by dragging also works with single clicks or
  taps.
- 2.5.8 (AA): pointer targets are at least 24 by 24 CSS px, or meet one of
  the criterion's exceptions.
- 3.2.6 (A): help that repeats across pages stays in the same relative order.
- 3.3.7 (A): a multi-step flow does not ask twice for the same information.
  It fills it in or lets the person pick it.
- 3.3.8 (AA): signing in does not depend on a memory or puzzle test. Allow
  paste and password managers.

## Markup rules

- Informative images get alt text that describes them. Decorative images get
  `alt=""` and are hidden from assistive tech.
- A button with only an icon gets an accessible name (`aria-label` or hidden
  text).
- Use landmark elements (`header`, `nav`, `main`, `footer`), exactly 1 `h1`,
  and no jumps in heading level.
- Size text in rem or em, so a page zoomed to 200% stays readable.
- Add a skip link to the main content.
- Never use a positive `tabindex`.
- Link text names the destination. Avoid "click here".
- Changing a field value never submits the form or changes the page.
- Announce status changes through a region with `aria-live="polite"`.
- Destructive actions ask for confirmation or offer undo.

## Keyboard

Tab and Shift+Tab move between controls. Keys inside a control depend on the
widget:

| Widget | Keys |
|--------|------|
| Button | Enter or Space activates |
| Link | Enter follows |
| Checkbox | Space toggles |
| Radio group | Arrows move and select |
| Tabs | Left and Right arrows move, Home and End jump to the ends |
| Menu button | Enter, Space or Down opens. Arrows move, Escape closes |
| Grid | Arrows move by cell |
| Dialog, popover | Escape closes |

Prefer native elements, which bring their keys with them. Every feature must
work with the keyboard alone.

## Focus handling

- Modal dialog opens: move focus inside it and keep Tab within it. Choose the
  starting point by content:
  - A form: the first field.
  - A short notice: the main action.
  - Long or structured text: a heading or the top of the body
    (`tabindex="-1"`), so reading starts at the beginning.
  - A destructive confirmation: Cancel, or the other least harmful choice.
- Escape, the close button and Cancel all dismiss. A click on the backdrop
  may also dismiss when nothing typed or chosen would be lost.
- On close, send focus back to whatever launched the dialog. If that control
  is gone, send it to the nearest logical place.
- Example: a "Delete album" dialog launched by a kebab menu button. Focus
  starts on Cancel, Tab cycles without leaving, Escape or Cancel dismisses
  it, and the kebab button gets focus again.
- Error: move focus to the message, or to the earliest field that failed
  validation.
- Freshly loaded content: move focus to its heading.
- Item deleted: focus goes to the next item, else the previous one, else the
  container.
- Tab lists and similar groups: only the active item sits in the tab order
  (roving `tabindex`). Arrow keys move between items and wrap at the ends.

## Testing

Automated checkers miss many problems. Always add manual passes. When you
can run the page, run them. When you cannot, list them in your result for the
person who can, and report them as `not checked`:

1. The whole flow with the keyboard only.
2. A screen reader.
3. Browser zoom at 200 percent.
4. The operating system's high-contrast mode.
5. The heading outline.
6. Form errors: trigger each one and follow it.
