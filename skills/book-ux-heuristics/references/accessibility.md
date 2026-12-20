# Accessibility baseline: WCAG 2.1 AA

The target is W3C WCAG 2.1, level AA. These checks are a sample of its
criteria, so passing them cannot establish conformance. Mark each pass, fail
or not checked. Numbers are success criteria.

- Images have text alternatives; decorative images have empty alt (1.1.1).
- Text contrast is at least 4.5:1, or 3:1 for large text (about 24 px regular
  or 19 px bold). Inactive, decorative and logo text is exempt (1.4.3).
- Controls, their states and needed graphics have 3:1 contrast. Inactive
  controls and unmodified browser styles are exempt (1.4.11).
- The keyboard focus is visible (2.4.7).
- Everything works by keyboard alone, and focus never gets stuck (2.1.1,
  2.1.2).
- Repeated blocks can be bypassed, by a skip link, headings or landmarks
  (2.4.1).
- Each page has a descriptive title (2.4.2).
- Every form field has a label tied to it in code, and every control has a
  name and role (1.3.1, 3.3.2, 4.1.2).
- Colour is never the only carrier of meaning (1.4.1).
- The page language is declared (3.1.1).
- Link purpose is clear from its text, or with its sentence, list item or
  table cell (2.4.4).
- Text resizes to 200% without loss, and content reflows at 320 CSS px wide,
  except where two-dimensional layout is needed (1.4.4, 1.4.10).

Targets of 44 x 44 CSS px are level AAA (2.5.5): advise them, but do not fail
an AA page for them.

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
reader, zoom, and a colour-blindness simulation. A check that you cannot run is
not checked.
