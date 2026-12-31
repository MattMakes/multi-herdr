---
name: book-refactoring-ui
description: Use when a web screen looks amateur, flat, cluttered or off and the cause is hierarchy or emphasis, when you style buttons, empty states, dialogs, menus, tables or charts, or when you plan a dashboard or a switch between light and dark themes.
---

# Visual polish for web interfaces

Goal: find why a web screen has weak hierarchy or emphasis, give fixes that
name the element and the lever to change, and apply the component, data
display and theme rules that the task touches.

This skill gives you rules to apply. Whether you edit the project's files or
only advise comes from your task, not from this skill. The skill ships no
script and needs no tool.

This skill adds the methods of a visual design book for developers
(*Refactoring UI*, Adam Wathan and Steve Schoger) to `ui-taste`. Our own
skills and the project's rules win when this book says something else.
`ui-taste` owns the tokens, the spacing, type and color scales,
contrast, shadows, interaction states, motion, dark-mode colors and the
scored review. Load `ui-taste` first when a fix needs a value (a size, a gap,
a color). If the project has its own tokens or scale, use those. If it has
neither, pick the nearest value that the code already uses and say so.

This skill adds:

1. 3 checks that find weak hierarchy, with a fix for each.
2. Rules for emphasis, button tiers, alignment, truncation, empty states,
   dialogs, menus, breadcrumbs and tabs.
3. Rules for charts, tables and dashboards.
4. Token layers and the theme switch for light and dark themes.
5. Keyboard and focus behavior for dialogs, menus, tabs and forms.

## Core method

- Decide hierarchy in grayscale first. Use size, weight and spacing before
  anything else. Add color only after the gray version reads well.
- Begin with more room than looks necessary, then take space away.
- Lift the important item by quieting the items around it, not only by
  making it louder.
- Never use hierarchy to bury a price, a contract term or the path to cancel.

The first 3 points and each number that a sheet calls a default are starting
points: you decide when the screen needs something else, and you say why. The
rule on prices, terms and the path to cancel, and each rule that a sheet calls
fixed, are not yours to change.

## Symptom to fix

Start from what the user says about the screen.

| The user says | Cause | Fix | Go to |
|---|---|---|---|
| Looks amateur | Cramped spacing, no width limits | Add room from the spacing scale, cap widths | `ui-taste` for the scale |
| Looks flat | No depth | Separate surfaces by lightness, then by a border | `ui-taste` for shadows |
| Hard to read | Line height, line length or contrast | Correct all 3 | `book-web-typography` for line height and length, `ui-taste` for contrast |
| Everything looks the same | No hierarchy | Vary size, weight and text color | Hierarchy checks |
| Cluttered | Same gap everywhere | Group related items, widen the gaps between groups | `ui-taste` for the scale |
| Colors clash | No palette | Reduce saturation, lean on grays | `ui-taste` for color |
| Buttons feel weak | No button tiers | Give the 1 primary action a filled color and quiet the others | `references/components.md` |

## Hierarchy checks

Run these checks inside a `ui-taste` review, or alone when the question is
only about hierarchy. You need a screenshot, a written description or the
markup. Do not judge from nothing. If you have none of them, ask whoever gave
you the task, once, and say which of the 3 you recommend they send. In a horch
fleet that is `horch tell orchestrator "[<role>] QUESTION: ..."`, with your
teammate name as `<role>`. With nobody to ask, report each check as
`not checked`, record the question in your result and continue with the rest
of the task.

How to judge without a tool: squint at the screenshot for the blur test, and
ignore hue for the grayscale test. From markup or a description, reason about
which element has the largest size, the heaviest weight and a filled color.

| Check | Passes when | Fix when it fails |
|---|---|---|
| Blur test | With the view blurred, the main element is still the first thing you notice. | Give the main element size, weight or a filled color, and quiet the rest. |
| Grayscale test | With all color stripped, the layout still reads in the right order. | Rebuild contrast with size, weight and gray level, not hue. |
| Quiet labels | Labels are visually weaker than the values they name. | Make labels smaller, a lighter gray or small uppercase, so the value wins. |

A check you cannot judge from what you have is `not checked`, never a pass.
Say why.

Example: a billing settings page shows labels as big and dark as their
values. Quiet labels fails. Fix: set the labels 1 step smaller on the type
scale and in the muted text token.

## Done when

1. When the task is about how a screen looks or reads: each of the 3 checks
   is reported as pass, fail or `not checked`, with the reason.
2. Each fail and each symptom has a fix that names the element and the lever
   (size, weight, gray level, spacing, fill).
3. You applied only the sheets whose topic is in the task, and your result
   names each rule you applied and each default you departed from.
4. Nothing in the result buries a price, a contract term or the path to
   cancel.

## Reference sheets

Load a sheet only when its topic comes up.

- `references/components.md`: emphasis levers and button tiers, images,
  avatars and icons, alignment, empty states, form layout and widths, corner
  radius of nested elements, truncation, dialogs, menus, breadcrumbs and tabs.
- `references/accessibility.md`: markup rules, keyboard use, focus handling
  and manual tests, for when you build or advise on a dialog, menu, tab row
  or form. To review existing code against WCAG, use
  `web-accessibility-audit`.
- `references/data-display.md`: picking a chart, chart rules, tables and
  dashboards.
- `references/dark-theme.md`: token layers, the theme switch and a dark
  theme review.
- `references/diagnosis-and-reading.md`: the books to cite.

## Scope

- Type choice and pairing: `book-web-typography`. Usability reviews:
  `book-ux-heuristics`. Look and scored critique: `ui-taste`.
- If you cite a book in your result, name it by title and author in plain
  text, with no link.
