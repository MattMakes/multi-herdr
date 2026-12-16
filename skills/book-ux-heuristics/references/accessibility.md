# Accessibility baseline: WCAG 2.1 AA

The target is conformance with W3C WCAG 2.1, level AA. Check at least:

- Images have text alternatives (decorative images have empty alt text).
- Contrast: at least 4.5:1 for normal text; at least 3:1 for large text
  (about 24 px regular or 19 px bold) and for interface parts such as input
  borders, icons and focus rings.
- The keyboard focus is always visible.
- Everything works by keyboard alone, and focus never gets stuck.
- A skip link leads past repeated navigation to the main content.
- Each page has a descriptive title.
- Every form field has a label that is programmatically tied to it.
- Colour is never the only carrier of meaning (add text, icons or patterns).
- The page language is declared.
- Link text makes sense out of context.
- The layout still works at 200% zoom and in a 320 px wide viewport.
- Tap areas measure 44 x 44 px or more.

## Contrast arithmetic

Relative luminance of an sRGB colour: for each channel c in 0..1, use
c / 12.92 when c <= 0.04045, else ((c + 0.055) / 1.055) ^ 2.4. Then
L = 0.2126 R + 0.7152 G + 0.0722 B. Ratio = (L_light + 0.05) / (L_dark + 0.05).

Example: grey `#9a9a9a` on white gives about 2.8:1. That fails the 4.5:1
minimum for body text. `#767676` on white gives about 4.5:1 and is the
lightest neutral grey that passes. `#595959` gives about 7:1 for more margin.

## Tools and limits

Start with an automated scanner for a fast first pass. Such tools catch only a
minority of issues. Always add manual checks: keyboard-only use, a screen
reader, zoom, and a colour-blindness simulation.
