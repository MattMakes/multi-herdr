# Quality floor and avoid list

Every UI edit meets the floor, even a one-line change. The avoid list applies when the brief does not ask for the device. A pinned brief overrides the avoid list (see `SKILL.md` section 3).

## Floor

| Area | Minimum |
|---|---|
| Contrast | Body copy and placeholders reach 4.5:1 against their background. Large text reaches 3:1. |
| Shadows | Each shadow has an offset and a soft blur. No hard, zero-blur offset blocks. |
| Heading rhythm | A heading has more space above it than below it, so it belongs to the text that follows. |
| Measure | Body lines hold 65 to 75 characters. |
| Display size | Display type stays at or below 6rem. |
| Tracking | Letter spacing never goes tighter than -0.04em. |
| Motion | One deliberate moment of motion per view, with an exponential ease-out curve. Respect reduced-motion settings. |
| States | Every interactive element has: focus, hover, disabled, loading, empty and error states, where each applies. |
| Themed details | Text selection, the caret, scrollbars and focus rings follow the theme. |
| Copy | Buttons name the action. Error text says what went wrong and how to recover. |

## Avoid list

These are defaults that make a surface look machine-made. Leave them out unless the brief asks for one.

1. A page built from a uniform grid of cards that each hold an icon, a heading and a line of text.
2. Cards inside cards.
3. A hero made of one big number and a small caption, repeated as a template.
4. A small label (an eyebrow) set above every heading.
5. Section numbers used as decoration.
6. Text filled with a gradient.
7. Frosted glass blur used only for decoration.
8. A thick colored stripe on one side of a rounded card.
9. Hard shadows offset with no blur.
10. Emoji or text glyphs in place of real icons.
11. Monospace text chosen purely for a technical flavor.
12. The operating system's default font used as the brand face.
13. Dark or light mode chosen because of the product category. Choose it from the scene where the product is used (see `references/build.md`).

Never use an emblem tied to a hate movement as ornament, whatever the brief says.

## Copy rules

- Keep the user's words. Rewrite copy only in `clarify`, or when the user asks.
- Ask before you replace a factual sentence or add a claim of any kind.
- Labels are short and specific. "Save draft" beats "Submit".
- Empty states tell the user what goes here and give the first action.
