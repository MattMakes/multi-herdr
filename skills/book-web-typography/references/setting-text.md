# Setting body text and headings

## Why reading gets tiring

Use this to explain reading fatigue to the user.

- Eyes do not glide along a line. They jump in short hops and stop briefly.
  Hop length varies with the script, the text and the reader.
- Readers recognize the letters of a word in parallel. Choose faces whose
  letters are easy to tell apart, not for distinct word shapes.
- **Legibility** is whether letters can be told apart. It belongs to the
  typeface.
- **Readability** is whether a person can keep reading for an hour without
  strain. It depends on how the text is set: size, spacing and measure.
- A very legible face can still be hard to read if it is set too small,
  too tight or too wide.

## Body copy

| Setting | Value |
|---|---|
| Size | 16px minimum. About 18px for reading-heavy pages and on phones. |
| Measure | Lines between 45 and 75 characters long, with 65 as the target. Start with a `ch`-based `max-width` (`ch` is the width of "0", not a character count), then count rendered copy in each target script. |
| Leading, body | 1.4 to 1.8. Longer lines need the upper end. |
| Leading, interface text | 1.3-1.4. |
| Leading, headings | 1.1-1.25. |

```css
article {
  max-width: min(65ch, 100%);
  line-height: 1.6;
  font-size: 1.125rem;
}

.toolbar {
  line-height: 1.35;
}

h1, h2, h3 {
  line-height: 1.2;
}
```

## Phones

Do not make body copy smaller on phones. People often hold a phone farther
from their eyes than designers assume. Keep body copy at 17 to 18px there,
and compress the heading scale instead (a smaller ratio, so big headings do
not take the whole screen).

## Heading hierarchy

1. Choose one ratio in the 1.2-1.5 range, and apply it level by level. A
   ratio of 1.25 from an 18px body gives about 22.5, 28.1 and 35.2px.
2. Between neighbor levels, change at most 2 of these 3: size, weight,
   color. Changing all 3 at once makes the steps noisy.
3. Give a heading a large top margin and a small bottom margin. The heading then belongs
   to the text that follows it, not to the text before it.
4. Never skip a level (for example h2 straight to h4).
5. Squint at the page. The levels should still read in order.
6. Avoid a single orphan word on a heading's last line. `text-wrap:
   balance` spreads the words across lines.

```css
:root {
  --step-0: 1.125rem;
  --step-1: calc(var(--step-0) * 1.25);
  --step-2: calc(var(--step-1) * 1.25);
  --step-3: calc(var(--step-2) * 1.25);
}

h2 {
  font-size: var(--step-2);
  margin-block: 2em 0.5em;
  text-wrap: balance;
}
```
