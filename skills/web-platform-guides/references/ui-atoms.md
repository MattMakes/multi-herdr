# UI atoms

Single controls and small parts. Support data is as of 2026-11.

## ui-atoms/carousel-effects

Use when: carousel slides must change scale, opacity or rotation as they pass through the scroller.

Rules:
1. Use 1 animation for the full passage, with the centered look at 50%, so entry and exit stay in step.
2. Use `view(inline)`, because the default axis is block and a carousel scrolls inline. Use `auto linear both` timing, so the scroll position alone drives the progress.
3. Declare `animation-timeline` after the `animation` shorthand, because the shorthand resets it.
4. Animate `scale`, `opacity` or `transform`, because size changes cost layout.
5. If no slide holds a focusable element, put `tabindex="0"` and a name on the scroller, because not all browsers make a scroller focusable. A list can take a name; a `div` needs a role such as `region`.
6. Scroll snap is optional. Use mandatory inline snap with center alignment, so a slide rests in its 50% state.
7. Test `animation-range: entry` together with the timeline, because some browsers have only a part of the feature.
8. Keep the animation in a motion query, because scale changes can disturb users who reduce motion.

Example:
```html
<ul class="reel" tabindex="0" aria-label="Featured trips">
  <li>Coast</li><li>Forest</li><li>Desert</li>
</ul>
<style>
  .reel { display: flex; overflow-x: auto; scroll-snap-type: x mandatory; }
  .reel > li { flex: 0 0 70%; scroll-snap-align: center; }
  @keyframes pass { 0%, 100% { scale: 0.5; } 50% { scale: 1; } }
  @media (prefers-reduced-motion: no-preference) {
    @supports (animation-timeline: view()) and (animation-range: entry) {
      .reel > li { animation: pass auto linear both; animation-timeline: view(inline); }
    }
  }
</style>
```

Fallback: none is necessary for decoration. If the effect is a requirement, run a script only when `CSS.supports('(animation-timeline: view()) and (animation-range: entry)')` is false and `matchMedia('(prefers-reduced-motion: no-preference)')` matches. Make 1 paused `Element.animate()` per slide and set its time on scroll from the slide center over the scroller width. Do not use `scroll-timeline-polyfill`; it is incomplete.

Support: scroll-driven animations are Baseline newly available since 2026-10-27 (Chrome 115, Edge 115, Firefox 159, Safari 26).

See also: ui-components/carousel, ui-atoms/scroll-hints.

## ui-atoms/component-color-scheme

Use when: 1 component must stay dark or light on a page with another scheme.

Rules:
1. Set `color-scheme` on the component when its native controls, scrollbars, `light-dark()` colors and descendants must all change. Code blocks, media players, previews, maps and embeds are good targets.
2. Do not use it for a simple colored surface such as a brand button, because it also changes everything inside.
3. Add `only` to stop automatic adaptation by the browser.
4. Set a background on the same element, or text of one scheme can show on the background of the other.
5. Set `color`, `accent-color` and other inherited colors again on the element, also to the same token. An inherited color was already resolved in the parent scheme.
6. Do not use `inherit` for a color there, for the same reason.
7. Do not register color tokens as a color type, because `light-dark()` then resolves where the token is declared. Register one only for a fixed copy, or for an animated property on the element.
8. Use `light-dark()` for colors only; it accepts no other values.
9. For an `iframe`, pass the theme in a URL parameter or with `postMessage()`, because Safari does not pass the parent scheme to `prefers-color-scheme` there.

Example:
```css
:root {
  color-scheme: light dark;
  --surface: light-dark(#ffffff, #14171c);
  --ink: light-dark(#1b1f24, #eef1f5);
  --accent: light-dark(#0b5cad, #7cb8ff);
}
body, .code-block {
  background: var(--surface);
  color: var(--ink);
  accent-color: var(--accent);
}
.code-block { color-scheme: only dark; }
```

Fallback: `color-scheme` is an enhancement. Without `light-dark()`, define light and dark values as properties, switch them on the root in a `prefers-color-scheme` query, then use the function in `@supports (color: light-dark(white, black))`. Do not repeat that query in each component.

Support: `color-scheme` is Baseline widely available since 2022-02-03 (Chrome 98, Edge 98, Firefox 96, Safari 13). `light-dark()` is newly available since 2024-05-13 (Chrome 123, Edge 123, Firefox 120, Safari 17.5).

See also: ui-components/dark-mode-toggle.

## ui-atoms/icons

Use when: you choose or build the way that a page shows icons.

Rules:
1. Use a CSS mask for a 1-color icon that CSS must select or recolor. Put an icon with its own colors in `background-image`, because a mask keeps only its shape.
2. Use SVG `use` when the symbol takes inherited color or custom properties. Third-party icons rarely expose more than color. Use inline SVG when page CSS must reach its parts. Do not recolor an `img` with filters; the result is inexact.
3. Embed a few core icons. Use a sprite or files for a large set, and measure a huge set on the page. Serve a sprite from the same origin, because cross-origin `use` fails with no message.
4. Put `viewBox` on the symbol and the size on the wrapper, and give sprite ids a namespace, so ids do not collide.
5. Register start and end icon properties with `inherits: false`, so a child does not show the icon of its parent. The pseudo-element then takes the value with `inherit`.
6. Size 1em, fill `currentColor`, gap 0.3em, centered on half the cap height with a 0.02em upward shift, so the icon follows the text. Add the gap only next to text.
7. Set `flex: none`, `pointer-events: none` and `forced-color-adjust: none`, which stop shrinkage, stolen clicks and loss in forced colors.
8. Give generated content an alternative text: empty for decoration. An icon-only control needs a name from a property or `aria-label`. An informative standalone icon also needs `role="img"`.
9. Keep 3:1 icon contrast in light and dark, so the shape stays visible.
10. Use root-relative or data URLs, because a relative URL in an unregistered property resolves from the sheet that uses it. To keep it relative to the declaring sheet, register it, put the URL type first in `syntax`, and set it on the root.

Example:
```css
@property --icon { syntax: "*"; inherits: false; }
:root { --icon-done: url("/icons/done.svg"); }
.save-status { --icon: var(--icon-done); }
@container style(--icon) {
  ::before {
    --icon: inherit;
    content: "" / "";
    display: inline-block;
    flex: none;
    inline-size: 1em;
    block-size: 1em;
    margin-inline-end: 0.3em;
    vertical-align: calc(0.5cap - 0.48em);
    background: currentColor;
    mask: var(--icon) center / contain no-repeat;
    pointer-events: none;
    forced-color-adjust: none;
  }
}
```

Fallback: test registration with `'registerProperty' in CSS`; without it, reset the properties on descendants. There is no simple test for style queries, so if a target browser lacks them, use class hooks and a `content` value that is invalid when no icon is set. Safari bugs 301609, 320220 and 325900 need a no-op animation and a reset in a layer.

Support: registered properties are Baseline newly available since 2024-07-09 (Chrome 85, Edge 85, Firefox 128, Safari 16.4). Style queries are newly available since 2026-05-19 (Chrome 111, Edge 111, Firefox 151, Safari 18). The CSS `d` property is limited (Chrome 52, Edge 79, Firefox 97; not in Safari).

See also: ui-components/copy-button, ui-components/toolbar.

## ui-atoms/anchored-tooltip

Use when: a tooltip with an arrow must restyle itself when it flips to the other side of its trigger.

Rules:
1. Open it with `popovertarget`, because the button then is its implicit anchor.
2. Reset `inset` and `margin` only where anchor positioning works, or the popover goes to the viewport corner.
3. Put `container-type: anchored` on the positioned element, together with `position-try-fallbacks`, because the query reads the chosen fallback.
4. Draw the arrow in a pseudo-element of an inner wrapper, because the query styles descendants only. To change the box look, style the wrapper.
5. Use logical fallbacks (`flip-block`, `flip-inline`), so writing modes work. Give the arrow content an empty text alternative, so it is not announced.
6. For long text, limit an inner element to `50dvb` minus the trigger height and let it scroll, so it fits on one side.
7. Do not let the tooltip cover a control that has keyboard focus (WCAG 2.4.11). Keyboard use does not close an auto popover, so move or dismiss it.

Example:
```html
<button type="button" popovertarget="ship-tip" aria-describedby="ship-tip">Shipping</button>
<div id="ship-tip" popover role="tooltip"><div class="tip">Ships in 2 days.</div></div>
<style>
  @supports (position-area: block-start) {
    #ship-tip { inset: auto; margin: 0.75rem; position-area: block-start; position-try-fallbacks: flip-block; }
  }
  @supports (container-type: anchored) {
    #ship-tip { container-type: anchored; overflow: visible; }
    .tip { position: relative; }
    .tip::before { content: "\25BC" / ""; position: absolute; inset-block: auto -1.2em; inset-inline-start: 1em; }
    @container anchored(fallback: flip-block) {
      .tip::before { content: "\25B2" / ""; inset-block: -1.2em auto; }
    }
  }
</style>
```

Fallback: the arrow change has no other method, so keep the arrow in `@supports (container-type: anchored)`. Without anchor positioning (`CSS.supports("anchor-name: --a")` is false), leave the popover centered or load `@oddbird/css-anchor-positioning` with explicit `anchor-name`, `position-anchor` and `anchor()` insets outside `@supports`. Without `popover` in `HTMLElement.prototype`, load `@oddbird/popover-polyfill`, match `:is(:popover-open, .\:popover-open)`, and hide popovers in `@supports not selector(:popover-open)` until it loads.

Support: anchored queries are limited (Chrome 143, Edge 143). Anchor positioning is limited (Chrome 157, Edge 157, Safari 27; not in Firefox). Popover is Baseline newly available since 2025-01-27 (Chrome 116, Edge 116, Firefox 125, Safari 17, Safari iOS 18.3).

See also: ui-atoms/anchored-panel, ui-components/hovercard, forms/slider.

## ui-atoms/pull-to-reveal

Use when: a search bar or filter starts hidden above a scroller and shows when the user pulls down.

Rules:
1. Put the hidden part first in the scroll container, then the main content, so a pull down reaches it.
2. Set `scroll-initial-target: nearest` on 1 element only, because with more the first in source order wins.
3. Add mandatory block snap with start alignment on both parts, so the bar rests fully shown or fully hidden.
4. Call `focus()` yourself if focus must move. The initial target moves the view only, and at once.
5. Expect a URL fragment and the `scroll-start` of the container to win over it.
6. Give a visible button that does the same with 1 click or Enter, because a pull needs a pointer. Name it by its target and make it at least 24 by 24 CSS px.

Example:
```html
<button type="button" id="show-search">Show note search</button>
<div class="pane">
  <search class="bar"><input id="q" type="search" aria-label="Search notes"></search>
  <div class="notes" id="notes"><p>First note</p></div>
</div>
<style>
  .pane { block-size: 20rem; overflow-y: auto; scroll-snap-type: y mandatory; }
  .bar { display: block; block-size: 4rem; scroll-snap-align: start; }
  .notes { min-block-size: 100%; scroll-snap-align: start; scroll-initial-target: nearest; }
</style>
<script>
  if (!CSS.supports("scroll-initial-target", "nearest")) {
    document.querySelector("#notes").scrollIntoView({ behavior: "instant", block: "start" });
  }
  document.querySelector("#show-search").addEventListener("click", () => document.querySelector("#q").focus());
</script>
```

Fallback: if `CSS.supports("scroll-initial-target", "nearest")` is false, call `scrollIntoView` on the main content with instant behavior and start alignment.

Support: limited. Chrome 133 (2025-02), Edge 133. Not in Firefox or Safari.

See also: ui-atoms/scroll-hints.

## ui-atoms/responsive-table

Use when: a data table must stay readable in a narrow container.

Rules:
1. Use semantic table markup with `caption` and row headers as `th`, so each cell has its headers.
2. Wrap the table in a region with `tabindex="0"`, named by the caption or a label, so keyboard users can scroll it.
3. Make column headers sticky at block start and row headers sticky at inline start. Give them a background and an explicit stacking order, or cells show through. Use `border-collapse: separate`, so borders move with sticky cells.
4. Limit the wrapper height, for example `min(500px, 80vh)`, so the sticky headers have a scroller.
5. Use a container query, so the table adapts to its own width and not to the viewport.
6. In the stacked form, hide the header row with `display: none`, show cells as blocks, and repeat each label in `::before` from a custom property. Map each data column explicitly; column 1 is the row header and gets no label.
7. Give alternative text only to generated content that is not text, because the labels must be read.
8. Test the stacked form with a screen reader, because `display: block` can remove table semantics.
9. Keep long cell text on 1 line where possible, so rows stay easy to compare.

Example:
```html
<div class="table-wrap" role="region" tabindex="0" aria-labelledby="plans">
  <table>
    <caption id="plans">Plans</caption>
    <thead><tr><th scope="col">Plan</th><th scope="col">Price</th></tr></thead>
    <tbody><tr><th scope="row">Team</th><td>20 EUR</td></tr></tbody>
  </table>
</div>
<style>
  .table-wrap { container-type: inline-size; overflow: auto; max-block-size: min(500px, 80vh); }
  table { border-collapse: separate; }
  thead th { position: sticky; inset-block-start: 0; z-index: 2; background: Canvas; }
  tbody th { position: sticky; inset-inline-start: 0; z-index: 1; background: Canvas; }
  @container (inline-size < 600px) {
    thead { display: none; }
    table, tbody, tr, th, td { display: block; }
    td:nth-child(2) { --label: "Price: "; }
    td::before { content: var(--label); }
  }
</style>
```

Fallback: without sticky positioning the wrapper still scrolls. No feature test is recorded.

Support: no support data is recorded for this guide. Check `@container` and `position: sticky` for your target browsers.

See also: ui-atoms/single-line-overflow, ui-atoms/scroll-hints.

## ui-atoms/scroll-aware-control

Use when: a back-to-top or floating control must show only after the user scrolls.

Rules:
1. Put `container-type: scroll-state` on the scroller, because the query reads its state and styles descendants.
2. Keep the control visible by default. Hide it inside the feature query only, so browsers without the feature still show it.
3. Hide it with `visibility` and opacity 0 at an offset of about 20px, so it leaves the tab order. A 0.3s transition softens the change.
4. Show it in `scroll-state(scrollable: top)`, which is true when there is content above.
5. Leave space at the block end of the content, so the control does not cover the last lines.
6. On `focusout` without a new target, focus the scroll region. A focused control that hides after a scroll drops focus to `body`.

Example:
```html
<div class="feed" role="region" aria-label="Feed" tabindex="0">
  <div class="items">Long content</div>
  <button type="button" class="to-top">Back to top</button>
</div>
<style>
  .feed { overflow-y: auto; block-size: 20rem; container-type: scroll-state; }
  .items { min-block-size: 60rem; padding-block-end: 4rem; }
  .to-top { position: sticky; inset-block-end: 1rem; }
  @supports (container-type: scroll-state) {
    .to-top { opacity: 0; visibility: hidden; translate: 0 20px; transition: opacity 0.3s, translate 0.3s, visibility 0.3s; }
    @container scroll-state(scrollable: top) { .to-top { opacity: 1; visibility: visible; translate: 0; } }
  }
</style>
<script>
  const feed = document.querySelector(".feed");
  const toTop = document.querySelector(".to-top");
  toTop.addEventListener("click", () => feed.scrollTo({ top: 0 }));
  toTop.addEventListener("focusout", (event) => { if (!event.relatedTarget) feed.focus({ preventScroll: true }); });
</script>
```

Fallback: `@supports (container-type: scroll-state)` gates the dynamic hiding, so the control stays visible elsewhere. If hiding is a requirement, observe a zero-size sentinel at the top of the scroller with `IntersectionObserver` and toggle a class.

Support: scroll-state queries are limited (Chrome 144, Edge 144, 2026-01). Not in Firefox or Safari.

See also: ui-atoms/scroll-hints, ui-atoms/sticky-header-state.

## ui-atoms/scroll-progress

Use when: you show how far the reader has scrolled.

Rules:
1. Use a fixed or absolute bar and scale it on the inline axis from 0 to 1, because a transform costs no layout.
2. Set the origin to the start edge, and mirror it in right-to-left text, so the bar grows in the reading direction.
3. Use `auto linear` timing with a `scroll()` timeline, so progress follows the scroll. State `root` or `self` if the nearest scrolling ancestor is not the source.
4. Declare `animation-timeline` after the `animation` shorthand, because the shorthand resets it.
5. Use a named timeline only if several elements share it. Put `timeline-scope` on a shared ancestor if the source is not an ancestor of the bar.
6. Add no ARIA to an empty CSS-only bar; it has nothing to announce. Put `aria-hidden` on it if it holds text or images.
7. Respect `prefers-reduced-motion`, as for other scroll effects.

Example:
```html
<div class="read-bar"></div>
<style>
  .read-bar {
    position: fixed;
    inset: 0 0 auto;
    block-size: 4px;
    background: #0b5cad;
    transform: scaleX(0);
    transform-origin: 0 50%;
  }
  .read-bar:dir(rtl) { transform-origin: 100% 50%; }
  @keyframes fill { to { transform: scaleX(1); } }
  @media (prefers-reduced-motion: no-preference) {
    @supports (animation-timeline: scroll()) {
      .read-bar { animation: fill auto linear; animation-timeline: scroll(root); }
    }
  }
</style>
```

Fallback: for decoration, none. If it is a requirement and `CSS.supports("animation-timeline: scroll()")` is false, a scroll listener sets the scale to the scroll position over the scrollable distance. If that distance is 0, set 0, so there is no division by 0. Do not use `scroll-timeline-polyfill`; it is incomplete.

Support: scroll-driven animations are Baseline newly available since 2026-10-27 (Chrome 115, Edge 115, Firefox 159, Safari 26).

See also: ui-atoms/shrinking-header, ui-components/progress.

## ui-atoms/scroll-hints

Use when: users must see that a region scrolls.

Rules:
1. Use a shadow for text, tables, forms or a fixed header and footer. Use a fade for horizontal item rows, non-solid backgrounds or a scroller without a boundary. The default is a shadow for vertical and a fade for horizontal, so the cue matches the content edge.
2. Draw shadows as sticky pseudo-elements with a negative margin equal to their height, so they take no space. Block layout, a 1-column grid or a flex column works best.
3. Set `pointer-events: none`, so the hint does not block clicks.
4. Show each shadow by a scroll-state query, so it appears only when that side can scroll.
5. For a fade, mask the scroller with an opaque layer minus a band at each end. Animate the band size on `scroll(self inline)`. Do not use 1 gradient clipped to the box, because it hides the focus outline; use a layer that is not clipped.
6. Register fade lengths with `@property`, or they jump.
7. Set `scroll-padding-inline` equal to the fade if the scroller snaps or has focusable items, so a focused item is not faded.
8. Flip gradient directions with `:dir(rtl)`, because they are physical.
9. Keep the scrollbar; the hint is secondary. If it is hidden, the hint needs 3:1 contrast and a fallback is mandatory.

Example:
```html
<div class="log" role="region" aria-label="Log" tabindex="0"><p>Entries</p></div>
<style>
  .log { max-block-size: 15rem; overflow-y: auto; container-type: scroll-state; }
  .log::before, .log::after {
    content: ""; display: block; position: sticky; block-size: 1rem;
    pointer-events: none; opacity: 0;
  }
  .log::before { inset-block-start: 0; margin-block-end: -1rem; background: linear-gradient(#0006, #0000); }
  .log::after { inset-block-end: 0; margin-block-start: -1rem; background: linear-gradient(#0000, #0006); }
  @container scroll-state(scrollable: top) { .log::before { opacity: 1; } }
  @container scroll-state(scrollable: bottom) { .log::after { opacity: 1; } }
</style>
```

Fallback: in `@supports not (container-type: scroll-state)`, fade the shadow in over about 2rem with a scroll-driven animation. Without that too, use background layers: scroll-attached shadows and surface-color cover layers with `background-attachment: local`; these need a solid background and sit behind opaque content. For other backgrounds, use an `IntersectionObserver` on the first and last child (threshold 1, root margin 1px), or 1px sentinels if a child is larger than the scroller.

Support: scroll-state queries are limited (Chrome 144, Edge 144, 2026-01). Scroll-driven animations are Baseline newly available since 2026-10-27 (Chrome 115, Edge 115, Firefox 159, Safari 26).

See also: ui-atoms/single-line-overflow, ui-components/tabs.

## ui-atoms/shrinking-header

Use when: a fixed header becomes smaller as the page scrolls.

Rules:
1. Animate from the large to the small size over a scroll distance equal to the difference, so the edge moves with the page. For 200px to 50px, use 150px.
2. Add body top padding equal to the first height, so the header does not cover the start of the page.
3. For a sticky header, set `scroll-padding-top` to its height, so it does not cover focus (WCAG 2.4.11). You can animate it on the same timeline.
4. Do not use percentage ranges on a static or relative element, because its size changes the scroll distance.
5. Test performance, because height is not a compositor property.
6. Declare `animation-timeline` and `animation-range` after the `animation` shorthand, because the shorthand resets them.
7. Include `animation-range` in the test, because some browsers have only a part of the feature.
8. Keep it in a motion query, because a size change on scroll is motion.

Example:
```css
html { scroll-padding-top: 200px; }
body { padding-block-start: 200px; }
.site-header {
  position: fixed;
  inset: 0 0 auto;
  block-size: 200px;
}
@keyframes shrink { to { block-size: 50px; } }
@media (prefers-reduced-motion: no-preference) {
  @supports (animation-timeline: scroll()) and (animation-range: 0% 100%) {
    .site-header {
      animation: shrink auto linear both;
      animation-timeline: scroll(block root);
      animation-range: 0px 150px;
    }
  }
}
```

Fallback: the header keeps its first size. If shrinking is a requirement and `CSS.supports("(animation-timeline: scroll()) and (animation-range: 0% 100%)")` is false, a scroll listener sets the height from the scrolled part. Do not use `scroll-timeline-polyfill`; it is incomplete.

Support: scroll-driven animations are Baseline newly available since 2026-10-27 (Chrome 115, Edge 115, Firefox 159, Safari 26).

See also: ui-atoms/sticky-header-state, ui-atoms/scroll-progress.

## ui-atoms/single-line-overflow

Use when: text must stay on 1 line but can be longer than its space.

Rules:
1. Keep the full text in the DOM and do not cut it in script, so name, find and copy use all of it.
2. Use `overflow: hidden`, not `clip`, because the fade and detection need a scroll container.
3. Let flex or grid items shrink with `min-inline-size: 0` on the item itself, also when the label is deeper. In a table use `table-layout: fixed` and a width, or the text widens the column.
4. Use an inset outline offset in a scrolling row, because a clipping ancestor cuts outlines.
5. For middle truncation, put the part that shrinks in a span and the end as plain text with no whitespace between, so no gap shows.
6. Fade only on overflow. A `scroll(self inline)` timeline is inactive without overflow, so an animation of a registered flag is the test. Derive the band from the flag. Do not use 1 gradient as the mask; it hides the outline.
7. For a short form, put both texts in markup and switch by a container query on a wrapper (a table cell ignores size containment). Hide the short text from assistive technology and selection. Hide the long one visually, not with `display: none`.
8. Reveal on hover and `:focus-visible`, with motion allowed only. Scroll in the box if nothing may move (element width minus text width, about 2s `ease-in`, stop 1px short so the timeline stays active). Expand chips (`max-inline-size` 12rem to max-content, 0.3s). Use a tooltip for long text, hidden from assistive technology if it repeats the label. Do not use `title` alone, and give touch users another route.
9. In script, compare `scrollWidth` with `clientWidth` in a `ResizeObserver`, and again when the text changes. Do not use a scrollable state query; it excludes hidden overflow.

Example:
```html
<p class="label"><span>Quarterly revenue report, final version</span></p>
<style>
  @property --cut { syntax: "<number>"; inherits: true; initial-value: 0; }
  @keyframes flag { from, to { --cut: 1; } }
  .label {
    overflow: hidden; white-space: nowrap; text-overflow: ellipsis; min-inline-size: 0;
    --band: calc(var(--cut) * 2em);
    animation: flag auto linear both;
    animation-timeline: scroll(self inline);
    mask: linear-gradient(#000 0 0) no-clip subtract,
      linear-gradient(to left, #000, #0000) right / var(--band) 100% no-repeat;
  }
  .label:dir(rtl) { mask: linear-gradient(#000 0 0) no-clip subtract, linear-gradient(to right, #000, #0000) left / var(--band) 100% no-repeat; }
  @container style(--cut: 1) { .label:hover > span { text-decoration: underline dotted; } }
</style>
```

Fallback: if `CSS.supports("animation-timeline: scroll()")` is false, toggle a class by `ResizeObserver` that sets `--cut: 1`. Without style queries, gate the hint on that class. Use 20rem in `@supports not (interpolate-size: allow-keywords)`.

Support: scroll-driven animations newly available since 2026-10-27 (Chrome 115, Edge 115, Firefox 159, Safari 26). Style queries newly available since 2026-05-19 (Chrome 111, Edge 111, Firefox 151, Safari 18). `interpolate-size` limited (Chrome 129, Edge 129). Size queries widely available since 2023-02-14. Masks widely available since 2023-12-07 (Chrome 120, Edge 120, Firefox 53, Safari 15.4).

See also: ui-atoms/scroll-hints, ui-atoms/responsive-table.

## ui-atoms/sticky-header-state

Use when: a sticky header must look different while it is stuck.

Rules:
1. Put `container-type: scroll-state` on the sticky element, not on the scroller, because the stuck state belongs to it. You can combine it with `inline-size`.
2. Give the container a name, because nested queries collide without one.
3. Style a child, because the query reaches descendants only.
4. Use logical edges such as `block-start`, so other writing directions work.
5. Set `scroll-padding-top` to at least the header height, so anchors and focus are not covered.
6. If the stuck state changes layout size, set `overflow-anchor: none` on the direct parent, not on the root. Without it the header can flicker.
7. Do not change the box size of an element that sticks at the bottom, because rule 6 does not protect it.

Example:
```html
<section class="chapter">
  <div class="stick"><h2 class="stick-face">Chapter 1</h2></div>
  <p>Chapter text</p>
</section>
<style>
  html { scroll-padding-top: 4rem; }
  .stick {
    position: sticky;
    inset-block-start: 0;
    container-type: scroll-state;
    container-name: chapter-head;
  }
  @container chapter-head scroll-state(stuck: block-start) {
    .stick-face { background: Canvas; box-shadow: 0 2px 6px #0004; }
  }
</style>
```

Fallback: without `@supports (container-type: scroll-state)` the header still sticks. If the change is essential, use an `IntersectionObserver` with threshold 1 and a top root margin of minus (top offset plus 1px), and toggle a class. Find the scroll ancestor from the computed overflow of the ancestors. Or put the sticky rules themselves in `@supports`.

Support: scroll-state queries are limited (Chrome 144, Edge 144, 2026-01). Not in Firefox or Safari.

See also: ui-atoms/shrinking-header, ui-atoms/scroll-aware-control.

## ui-atoms/anchored-panel

Use when: a button opens a panel that must stay in the viewport.

Rules:
1. Open it with `popovertarget`, which gives an implicit anchor, so native support needs no anchor names.
2. Choose 1 `position-area` of the 3 by 3 grid, for example below and spanning to the inline end, so the panel has 1 home position. Reset `inset` to `auto`, because the popover default fights the area.
3. Use logical keywords and do not mix them with physical ones in 1 `position-area`, because a mix is not valid.
4. Give 3 fallbacks (flip block, flip inline, both), so each viewport corner has a position that fits.
5. Do not add `role="menu"`, `menuitem` or `aria-haspopup`. This is a button group, and those roles promise the full menu keyboard behavior.
6. Keep the reset and the area in `@supports`, or an unsupported popover goes to the viewport corner.

Example:
```html
<button type="button" popovertarget="share">Share</button>
<div id="share" popover="auto">
  <button type="button">Email</button>
  <button type="button">Copy link</button>
</div>
<style>
  @supports (position-area: block-end span-inline-end) {
    #share {
      inset: auto;
      margin: 0.5rem 0;
      position-area: block-end span-inline-end;
      position-try-fallbacks: flip-block, flip-inline, flip-block flip-inline;
    }
  }
</style>
```

Fallback: test with `CSS.supports("anchor-name: --a")`. Without it, show a fixed bottom sheet in `@supports not (position-area: block-end span-inline-end)`, or load `@oddbird/css-anchor-positioning` with explicit `anchor-name`, `position-anchor` and `anchor()` insets outside `@supports`. Without `popover` in `HTMLElement.prototype`, load `@oddbird/popover-polyfill`, match `:is(:popover-open, .\:popover-open)`, and hide popovers in `@supports not selector(:popover-open)` until it loads.

Support: Popover is Baseline newly available since 2025-01-27 (Chrome 116, Edge 116, Firefox 125, Safari 17, Safari iOS 18.3). Anchor positioning is limited (Chrome 157, Edge 157, Safari 27; not in Firefox).

See also: ui-atoms/anchored-tooltip, ui-components/menu, ui-components/hovercard.
