# Accessibility

Target: WCAG 2.1 level AA. Contrast, visible focus, touch targets, errors
that do not rely on color, and reduced motion are gates in the `ui-taste`
rubric. This sheet adds the rest.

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

| Key | Action |
|-----|--------|
| Tab / Shift+Tab | Move focus forward / back |
| Enter, Space | Trigger the focused control |
| Arrow keys | Step between parts of one widget (tabs, menus, grids) |
| Escape | Close the dialog, menu or popover |

Every feature must work with the keyboard alone.

## Focus handling

- Dialog opens: put focus on its earliest focusable element. Trap Tab within
  the dialog. Only Escape or the X button releases it. On close, send focus
  back to whatever launched the dialog.
- Example: a "Delete album" dialog launched by a kebab menu button. Focus
  starts on the dialog's earliest control, Tab cycles without leaving,
  Escape dismisses the dialog, and the kebab button gets focus again.
- Error: move focus to the message, or to the earliest field that failed
  validation.
- Freshly loaded content: move focus to its heading.
- Item deleted: focus goes to the next item, else the previous one, else the
  container.
- Tab lists and similar groups: only the active item sits in the tab order
  (roving `tabindex`). Arrow keys move between items and wrap at the ends.

## Testing

Automated checkers miss many problems. Always add manual passes:

1. The whole flow with the keyboard only.
2. A screen reader.
3. Browser zoom at 200 percent.
4. The operating system's high-contrast mode.
5. The heading outline.
6. Form errors: trigger each one and follow it.
