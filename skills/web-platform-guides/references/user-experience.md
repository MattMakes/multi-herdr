# User experience guides

Support data is as of 2026-11.

## user-experience/content-first-noise-reduction

Use when: a page must give most of its space and attention to content.

Rules:

1. Show no modal, interstitial or full-screen promotion at load, because nobody asked for it.
2. Put a legally required notice in a small non-modal bar, well below 15% of the viewport, with a text-labelled dismiss button.
3. Block the user only for consequential actions: deletion, payment, personal data change. Use non-blocking messages for the rest.
4. Reserve space for images, ads and embeds. Do not insert content above the visible area or open an overlay without a request.
5. Keep each fixed or sticky bar below 12% of viewport height, on 1 row, and do not stack sticky bars.
6. Hide a top bar on scroll down and show it on scroll up; move bottom bars down the same way. Use `transform`, so layout does not move.
7. Keep the bar visible at the page top (also after Home) and while it holds focus. `scrolled` does not change on such jumps, so also test that the page is scrollable to the top.
8. Give link targets a scroll margin of at least the bar height, so the bar does not cover them.
9. Alternatively, shrink the bar to less than 80% of its height.
10. Put secondary menus, tips and overflow actions in popovers; an automatic one closes on Esc and outside click. Use a side drawer for large sets and a horizontal scroller for related items.
11. Put long, rarely read content in closed `<details>`.

Example:

```css
:root { --bar: 3rem; }
html { container-type: scroll-state; }
.bar { position: sticky; inset-block-start: 0; block-size: var(--bar); transition: transform 0.2s; }
:target { scroll-margin-top: var(--bar); }
@container scroll-state((scrolled: bottom) and (scrollable: top)) {
  .bar { transform: translateY(-100%); }
}
.bar:focus-within { transform: none; }
@media (prefers-reduced-motion: reduce) { .bar { transition: none; } }
```

Fallback:

- Bar: it stays visible without `CSS.supports('container-type', 'scroll-state')`. If hiding is required, a passive `scroll` listener limits the position to the valid range (overscroll), compares it with the last one, and toggles a class only past the bar height. The class rule excludes a bar with focus.
- Popover: load a polyfill only if `'popover' in HTMLElement.prototype` is false. Set it by attribute, not by property, before the polyfill runs; group `:popover-open` with the polyfill class in `:is()`; hide unopened popovers in a support test.
- Commands: prefer `popovertarget`. Load an invoker polyfill if `'commandForElement' in HTMLButtonElement.prototype` is false.

Support (as of 2026-11): scroll-state queries Limited: Chrome and Edge 144 (2026-01); not Firefox or Safari. Popover Newly, 2025-01-27. Invoker commands Newly, 2025-12-12 (Chrome and Edge 135, Firefox 144, Safari 26.2).

See also: ui-components/navigation-drawer, ui-behaviors/declarative-dialog-popover-control, ui-atoms/shrinking-header, user-experience/natural-interactions

## user-experience/form-factor-adaptation

Use when: 1 interface must work on phone, tablet, foldable and desktop, with touch, mouse and keyboard.

Rules:

1. Make controls at least 24 by 24 CSS px (WCAG 2.5.8), and 44 by 44 on coarse pointers (2.5.5). Links in sentences are exempt.
2. For a checkbox or radio, size the wrapping label. Extend a small icon's hit area with a pseudo-element; hit areas must not overlap or leave the screen.
3. Use container queries for component layout and media queries for input type and preferences. Name nested containers; a container cannot style itself by its own query.
4. Do not query block size on an `inline-size` container, which does not measure it. `size` needs a definite height.
5. With edge-to-edge display, pad fixed UI by the safe-area insets, with the normal padding as minimum.
6. Set scroll padding to the bar height plus inset, so focus is not hidden (WCAG 2.4.11).
7. Use balanced wrapping on short headings and `pretty` on body text, not on all elements, because both cost layout time.
8. Give each icon-only button a name and hide its decorative icon.
9. Clip or collapse nothing down to 320 CSS px (WCAG 1.4.10). Tables, maps and diagrams can scroll in their own named, focusable region.
10. Media: maximum inline size 100%. Text: `break-word`. Links and code: `anywhere`, but not normal text, because words then break in narrow flex items and cells.
11. Let non-control flex items shrink to 0 and let rows of controls wrap.
12. Use a minimum height for text boxes. Do not truncate headings, clip controls or hide page overflow on `html` or `body`; correct the wide element.

Example:

```css
:root { --target: 24px; }
@media (pointer: coarse) { :root { --target: 44px; } }
:where(button, select, input:not([type="checkbox"], [type="radio"]), label:has(> :is([type="checkbox"], [type="radio"]))) {
  min-block-size: var(--target);
  min-inline-size: var(--target);
}
.bottom-bar {
  position: fixed;
  inset: auto 0 0;
  min-block-size: 3.5rem;
  padding-block-end: max(0.75rem, env(safe-area-inset-bottom));
}
html { scroll-padding-bottom: calc(3.5rem + env(safe-area-inset-bottom)); }
:where(h1, h2) { text-wrap: balance; }
```

Edge-to-edge display needs `viewport-fit=cover` in the viewport meta.

Fallback: unsupported `text-wrap` values are ignored, so none is needed. Feature test: `@supports (text-wrap: pretty)`.

Support (as of 2026-11): `balance` Newly, 2024-05-13 (Chrome and Edge 114, Firefox 121, Safari 17.5). `pretty` Limited: Chrome and Edge 117, Safari 26; not Firefox.

See also: css/responsive-design, css/size-aware-styling, css/content-based-styling, accessibility/respect-os-text-scale, visual-design/improve-text-layout-and-legibility, ui-atoms/responsive-table

## user-experience/natural-interactions

Use when: controls, overlays and scrollers need direct feedback and full non-mouse operation.

Rules:

1. Give hover, press and focus different signals that stay visible together, such as shadow, scale of 0.97 and outline, for about 150ms.
2. Use `:focus-visible`, and do not remove an outline without a replacement of at least 3:1 contrast (WCAG 1.4.11). `CanvasText` follows the colour scheme and forced colours; `currentColor` can equal the page colour.
3. Open an overlay from its trigger: set the transform origin to the corner that touches it, and change it with the placement.
4. Use a declarative popover button, which is also the implicit anchor. Reset inset and margin, which centre a popover by default.
5. Animate only transform properties and opacity. Put scale motion in a no-preference query, with a fade as the base.
6. For a spring, use `linear()` with a value a little above 1, about 300ms. Write it in the declaration; through a custom property the earlier declaration is also lost.
7. Build horizontal rows from native overflow with mandatory snap and start alignment, such as 85% wide items. No touch listeners.
8. If no item can take focus, make the scroller a named, focusable region, so keyboard users can scroll.
9. Blur (6px) is optional, only for large, fast moves of about 300ms with motion permission; it is not only compositor work.
10. Use buttons for actions and links for navigation. Hover is never the only way: support click, tap and keys. An overlay stays when the pointer moves to it and closes with Esc (WCAG 2.1.1, 1.4.13).
11. Show hover actions also on focus within, and always on devices without hover.

Example:

```html
<style>
  .menu { inset: auto; margin: 0; position-area: block-end span-inline-end; transform-origin: top left; opacity: 0; }
  .menu:popover-open { opacity: 1; animation: fade 150ms; }
  @keyframes fade { from { opacity: 0; } }
  @keyframes grow { from { opacity: 0; scale: 0.9; } }
  @media (prefers-reduced-motion: no-preference) {
    .menu:popover-open { animation: grow 300ms ease-out; animation: grow 300ms linear(0, 0.6, 1.04, 1); }
    .trigger:active { scale: 0.97; }
  }
  .trigger:hover { box-shadow: 0 2px 6px rgb(0 0 0 / 0.3); }
  .trigger:focus-visible { outline: 2px solid CanvasText; outline-offset: 2px; }
  .item .actions { opacity: 0; }
  .item:is(:hover, :focus-within) .actions { opacity: 1; }
  @media (hover: none) { .item .actions { opacity: 1; } }
</style>
<button class="trigger" popovertarget="sort">Sort</button>
<div class="menu" id="sort" popover><button type="button">Newest</button></div>
```

Fallback: if `'popover' in HTMLElement.prototype` is false, load a polyfill and group `:popover-open` with its class in `:is()`. If `CSS.supports('position-area: bottom')` is false, set top and left from the trigger's `getBoundingClientRect()` at `beforetoggle`. Put a keyword-eased declaration before a `linear()` one.

Support (as of 2026-11): Popover Newly, 2025-01-27. Implicit anchor from `popovertarget` Newly, 2026-01-13 (Chrome and Edge 133, Firefox 147, Safari 26). `linear()` Widely, 2023-12-11.

See also: ui-behaviors/motion, ui-atoms/anchored-panel, ui-components/carousel, ui-components/menu, ui-behaviors/physics-based-easing, ui-behaviors/swipe-to-reveal, accessibility/accessibility
