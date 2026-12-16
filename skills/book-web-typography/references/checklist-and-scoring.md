# Readability checklist and score

Use this when the user hands over HTML, CSS or a written design and wants
to know how readable it is.

## Before you score

You need something to look at. With no HTML, CSS or description, ask the
orchestrator for one. Do not guess a score. If the task asks only for
general pointers, give them, and say that no score was made.

## The 10 items

Each item is pass, fail or unverified. The score is the number of passes.

| # | Item | Passes when |
|---|---|---|
| 1 | Body size | Body copy is 16px (1rem) or larger. |
| 2 | Measure | Rendered body lines hold at most 75 characters, counted with real copy in each target script. |
| 3 | Body leading | `line-height` on body copy is 1.4 or more. |
| 4 | Level contrast | Each type level is clearly different from its neighbor (size, weight or color). |
| 5 | Real-world test | The type was checked at its real sizes on real screens. |
| 6 | Font bytes | All font files together weigh less than 200 KB. |
| 7 | Fallback | Every web-font stack ends with local fonts, then a generic keyword; `system-ui` alone passes. |
| 8 | Zoom | Text reaches 200% size with no lost content or function. |
| 9 | Heading orphans | No heading ends with one lonely word on its last line. |
| 10 | Links | Links in text differ by more than color, or have 3:1 contrast with the text around them plus a non-color cue on hover and focus. |

## Blockers

Check these 3 beside the items, with evidence:

- text contrast is at least 4.5:1, or 3:1 for large text (about 24 px regular
  or 19 px bold);
- item 8 passes;
- content reflows at 320 CSS px wide without two-way scrolling, except where
  two-dimensional layout is needed.

A failed blocker caps the score at 3 and its fix goes first. An unverified
blocker caps the score at 8.

### Unverified items

Some facts are not visible in what the user shared: the real byte size of
font files, the license, how the page behaves at 200% zoom, whether anyone
tested on a phone. Mark such an item `unverified`, say what evidence would
settle it, and do not add it to the score. A review may therefore score low
because of missing evidence. Say so, and tell the user how to check.

## Score bands

- **9 to 10**: the type is in good shape. Mention small refinements only.
- **About 5**: the text reads well enough, but common safeguards are missing,
  such as a measure limit, fallbacks or zoom tolerance.
- **3 or less**: serious trouble. Typical causes are tiny body copy, lines
  with no width limit, invisible text during the font download, or headings that look
  the same as body text.

## Report format

```
Readability score: N/10

Failing:
- <item>: <what is wrong now> -> <fix, with a value or CSS>

Unverified:
- <item>: <what you need to see to judge it>

Passing:
- <item list>

Blockers: <failed or unverified ones>, or none
```

Every review gives the current score and names every failing item. Put
fixes in priority order: blockers, then body size, measure and leading,
because they change every paragraph.

## Worked example: weak blog stylesheet

The user describes a blog: paragraphs at 14px, `line-height: 1.2`, a 1400px
column with no max width, a custom face with no fallback, and 4 separate
weight files, 90 KB apiece.

- Item 1 fails: 14px is below 16px. Fix: 18px body for a reading site.
- Item 2 fails: a 1400px column at 14px holds far more than 75 characters.
  Fix: start with `max-width: 65ch`, then count the rendered characters.
- Item 3 fails: 1.2 is cramped for prose. Fix: `line-height: 1.6`.
- Item 6 fails: 4 x 90 KB is 360 KB. Fix: one variable WOFF2 file that
  covers the weights in use, subset to the needed characters.
- Item 7 fails: the stack has no fallback. Fix: add a metric-close installed
  face and a generic family.
- Items 4, 5, 8, 9 and 10 are unverified: the description says nothing
  about heading styles, device tests, zoom, heading wraps or link styling.
- Blockers: contrast, zoom and reflow are unverified.

Score: 0/10, with 5 failures and 5 unverified items. That is in the
3-or-less band.

```css
body {
  font-family: "Blog Text", Georgia, "Times New Roman", serif;
  line-height: 1.6;
  font-size: 1.125rem;
}

.post-body {
  max-width: 65ch;
  margin-inline: auto;
}
```
