# Layout, space, and hierarchy

Generated pages are caught by structure before color: hero, three cards, CTA band, link-farm footer; everything centered; every gap 24 px. Two pages for two briefs must look like two sites, not two color swaps.

For the choice of a layout mode, read `css/css-layout`.

## Hierarchy

- Each view has one primary element. Size, weight, contrast, and position all point at it. A reader names the primary, secondary, and tertiary items within 2 seconds.
- Create depth with scale, weight, and lightness before shadow. Use at most one shadow style.
- Group by proximity: space inside a group is smaller than space between groups (roughly half).
- Align to a small number of edges. Accidental misalignment (a centered narrow heading over a left-aligned wide grid) reads as a mistake; a deliberate break reads as design. Choose on purpose.

## Spacing scale

One scale on a 4 px base, named by role. Every padding, margin, gap, and inset uses it.

```css
:root {
  --space-3xs: 0.125rem; /* 2  */
  --space-2xs: 0.25rem;  /* 4  */
  --space-xs:  0.5rem;   /* 8  */
  --space-sm:  0.75rem;  /* 12 */
  --space-md:  1rem;     /* 16 */
  --space-lg:  1.5rem;   /* 24 */
  --space-xl:  2.5rem;   /* 40 */
  --space-2xl: 4rem;     /* 64 */
  --space-3xl: 6rem;     /* 96 */
  --space-4xl: 9rem;     /* 144 */
}
```

In Tailwind, extend the theme instead of using arbitrary values. Use `gap` for siblings; use `margin` only for optical correction or breaking out of flow.

Vary the rhythm: tighten one section, open another. Sections with identical padding top to bottom read as a template. A section's bottom padding is often larger than its top.

## Density

Choose a density in the design read and hold it:

| Density | Section spacing | Use |
| --- | --- | --- |
| Airy | `--space-3xl` to `--space-4xl` | brand, portfolio, editorial, luxury |
| Medium | `--space-2xl` to `--space-3xl` | most marketing and product pages |
| Dense | `--space-xl` to `--space-2xl`; rules instead of cards; mono or tabular numbers | dashboards, data, docs |

## Layout variety

Goal: the rhythm changes as the reader scrolls, and one thing dominates each view. You compose the page; the counts and column values below are starting points.

- **One primary axis per layout.** Left-biased, right-biased, or a deliberate asymmetric grid. Centered is a choice for statements, not a default.
- **Consider one break of the grid.** One element that crosses a column edge (a pull quote, an image, a number) can make a page feel composed.
- **Vary column widths.** `grid-template-columns: 1.2fr 1fr 0.8fr`, or a 12-column grid with different spans, instead of equal thirds.
- **Vary the section layout family**, for example split, grid, list, full-bleed statement, table, quote, sticky stack, marquee. A page that repeats one family reads as a template. Starting point: about half as many families as sections. Gate L5 limits only the run of one family.
- **Cards only for real objects.** A card is a thing a user can pick, open, or move. Otherwise group with spacing, a rule, or a tinted band. Never a card inside a card.
- **Bento grids:** exactly as many cells as you have content, no empty cells, varied cell sizes, and at least two cells with real visual variation (an image, a chart, a tint). Place the cells so the spans interlock in DOM order. `grid-auto-flow: dense` only when no cell is interactive, because focus follows DOM order (`css/css-layout`).
- **Section heads:** a heading alone is usually enough. A label above it is optional and stacked in the same column. A paragraph under the heading is stacked, at most 65 ch.
- **Long lists (more than 5 items):** group into 2 or 3 clusters, use cards with a visual each, columns, tabs (`ui-components/tabs`), or a `<details>` disclosure (`ui-components/accordion`), instead of one long divided list.

## Hero

Goal: in the first view the reader learns what this is and what to do, and sees that more follows. The sizes below are starting points.

- Height follows content, so the next section peeks in: about 60 to 88% of the first view, not a forced full screen.
- The first view passes gate L4 in `rubric.md`. The lengths of the headline and the supporting line are in `copy.md`, Lengths.
- At most 4 text elements: an optional label, the headline, the supporting line, the actions (one primary, at most one secondary). Logos, pricing hints, feature bullets, and trust strips go in the next section.
- More space below than above, so the hero reads as one group: bottom padding about 1.3 times the top, top padding up to about 6rem on desktop.
- Plan headline size and visual size together (`typography.md`, hero sizing).

## Navigation and footer

- The nav fits on one line at 1024 px and is 80 px tall or less (64 to 72 px typical). It shows the current page.
- Shape the nav and the footer for the site: a two-link bar for a two-destination site, a floating pill, a masthead for editorial, a side rail for long docs, a search-first bar for search-heavy products. Use the four-column link footer only for real hubs.
- One label per intent across nav, hero, and footer (`copy.md`, Buttons and links).

## Z-index

A named scale for layers inside the page; nothing outside it. Modals, menus, tooltips, and toasts are a native `<dialog>` or a popover: they are in the top layer and need no z-index (`css/css-layout`).

```css
:root { --z-raised: 10; --z-sticky: 200; --z-sticky-nav: 300; }
```

A second sticky element under a sticky nav uses `top: var(--nav-height)`, not `top: 0`. Set `scroll-padding-top` on the scroller to the height of the sticky bars, so they do not cover focus or anchor targets (`ui-atoms/sticky-header-state`).

## Responsive floor

The floor is gates L2 and L3 at the six widths. The lines below are the defaults that get you there.

- Mobile-first: base styles for the smallest width, `min-width` queries upward, breakpoints in `rem` where the content breaks. Media queries are for the page and user preferences; a component adapts with a container query (`css/responsive-design`, `css/size-aware-styling`).
- Do not hide or clip page overflow on `html` or `body`. Find and correct the wide element (`user-experience/form-factor-adaptation`).
- Image-bearing grid tracks and display headings: gate L6. Keep `overflow-wrap: anywhere` for links and code.
- Asymmetric desktop layouts collapse to one column below about 768 px, declared in the same component.
- Clickable labels never wrap: shorten the label first, then `white-space: nowrap`, then collapse the nav when a measurement shows that the links do not fit (`ui-components/navbar`).
- Container: `max-width` about 1200 to 1440 px with fluid side padding, `padding-inline: clamp(1rem, 4vw, 4rem)`.
- `dvh` or `svh` for full-height sections; never `100vh` or `100vw`.
- Hover effects inside `@media (hover: hover)`; touch has an equivalent.
- `width` and `height` attributes on every image; `srcset` for responsive images.
- Use logical properties (`margin-inline`, `padding-block`) so RTL works; leave 30% slack for longer translations.

## When it looks fine but flat

First name what is weak: hierarchy (nothing leads), rhythm (every section weighs the same), or specificity (it could be any product). Then make one change that serves the brief, render, and look again. Examples:

- Hierarchy: make one column wider, or move the primary action off the center axis.
- Rhythm: change one section's padding, or remove a card and leave the space empty.
- Specificity: replace a generic section with content only this brief has, or let that content break the grid.
