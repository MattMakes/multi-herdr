---
name: book-refactoring-ui
description: Use when a web screen looks amateur, flat, cluttered or off and the cause is hierarchy or emphasis, when you style buttons, empty states, dialogs, menus, tables or charts, or when you plan a dashboard or a switch between light and dark themes.
---

# Visual polish for web interfaces

Our own skills and the project's rules win when this book says something else.

This skill adds the methods of a visual design book for developers to
`ui-taste`. `ui-taste` owns the tokens, the spacing, type and color scales,
contrast, shadows, interaction states, motion, dark-mode colors and the
scored review. Use it for those. This skill adds:

1. 3 checks that find weak hierarchy, with a fix for each.
2. Rules for emphasis, button tiers, alignment, truncation, empty states,
   dialogs, menus, breadcrumbs and tabs.
3. Rules for charts, tables and dashboards.
4. Token layers and the theme switch for light and dark themes.

## Core method

- Decide hierarchy in grayscale first. Use size, weight and spacing before
  anything else. Add color only after the gray version reads well.
- Begin with more room than looks necessary, then take space away.
- Lift the important item by quieting the items around it, not only by
  making it louder.
- Never use hierarchy to bury a price, a contract term or the path to cancel.

## Hierarchy checks

Run these checks inside a `ui-taste` review, or alone when the question is
only about hierarchy. You need a screenshot, a written description or the
markup. If you have none of them, ask the orchestrator:
`horch tell orchestrator "[<role>] QUESTION: ..."`. Do not judge from nothing.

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

## Reference sheets

Load a sheet only when its topic comes up.

- `references/components.md`: emphasis levers and button tiers, images,
  avatars and icons, alignment, empty states, form layout and widths, corner
  radius of nested elements, truncation, dialogs, menus, breadcrumbs and tabs.
- `references/accessibility.md`: markup rules, keyboard use, focus handling
  and manual tests.
- `references/data-display.md`: picking a chart, chart rules, tables and
  dashboards.
- `references/dark-theme.md`: token layers, the theme switch and a dark
  theme review.
- `references/diagnosis-and-reading.md`: symptom table and the book.

## Scope

- Type choice and pairing: `book-web-typography`. Usability reviews:
  `book-ux-heuristics`. Look and scored critique: `ui-taste`.
- Name books by title and author in plain text, with no link.

## What this skill touches

Nothing outside the conversation. It opens no file, starts no process and
makes no network connection. You give advice, plus sample CSS written by
you, in the reply.
