# CSS guides

Support data is as of 2026-11.

## css/animate-to-intrinsic-sizes

Use when: a panel or element must animate smoothly between a fixed size and the size of its content.

Rules:

1. Set `interpolate-size: allow-keywords` on `:root`. It inherits, and the initial `numeric-only` leaves old pages as they are.
2. Transition the sizing property, such as `block-size`, for 0.3 to 0.5 s.
3. Make 1 end of the transition a length or percentage. Keyword to keyword does not animate.
4. Use `calc-size()` only when the target needs arithmetic. It enables interpolation for that property without the opt-in.
5. Use 1 intrinsic keyword per `calc-size()`. Two different ones are invalid.
6. Add `overflow: hidden`, so content does not spill during the motion.
7. Remove the transition under `prefers-reduced-motion: reduce`.
8. Make collapsed content unreachable. Size 0 hides it only from view, so set `hidden` after the transition ends.
9. Wait only for `CSSTransition` objects, so that other animations do not delay the step.
10. Keep `aria-expanded` equal to the real state. Pair `:hover` with `:focus-visible` for hover expansion.

Example:

```css
:root { interpolate-size: allow-keywords; }
.panel { block-size: 0; overflow: hidden; transition: block-size 0.35s ease; }
.panel.open { block-size: auto; }
@media (prefers-reduced-motion: reduce) { .panel { transition: none; } }
```

```js
async function toggle(button, panel) {
  const open = button.getAttribute('aria-expanded') !== 'true';
  panel.hidden = false;
  panel.getBoundingClientRect();
  button.setAttribute('aria-expanded', String(open));
  panel.classList.toggle('open', open);
  const running = panel.getAnimations().filter((a) => a instanceof CSSTransition);
  await Promise.allSettled(running.map((a) => a.finished));
  if (!panel.classList.contains('open')) panel.hidden = true;
}
```

Fallback: the size changes at once, which is acceptable. Feature test: `@supports (interpolate-size: allow-keywords)`. Put a plain keyword before each `calc-size()` declaration, because an old browser drops the whole declaration.

Support: `interpolate-size` and `calc-size()` Limited availability, as of 2026-11. Chrome and Edge 129 (2024-09). Not in Firefox or Safari.

See also: css/calculate-with-intrinsic-sizes, ui-behaviors/animate-element-entry-exit

## css/atrule-support-conditionals

Use when: some CSS must apply only in browsers that understand a given at-rule.

Rules:

1. Use `@supports at-rule(@name)` for rules outside the at-rule that depend on it. It can wrap rules or nest in a rule.
2. Do not wrap an at-rule in a test for itself alone. Unknown at-rules are ignored anyway.
3. Expect a name check only. Preludes, descriptors and nested syntax are not checked.
4. Prefer a test of a property, value or selector that shipped with the at-rule, such as a custom function call used as a value for `@function`. It works in more browsers.
5. For container queries, test `container-type` with `size`, `scroll-state` or `anchored`.
6. Do not test `container-type: style`; that value does not exist. Use a style query that is always true: a condition or its negation.
7. For `@property`, register a non-inheriting property with no initial value and give the root a single space. On a descendant, `var()` uses its fallback only if registration worked.
8. Use that method only below the root and only where an empty value is valid. Otherwise it gives a wrong result.
9. For a one-property condition, register a property whose initial value is the conditional part, and read it with an empty fallback.
10. Use JS last: test the rule interface on `globalThis`, or parse a sheet with `replaceSync()` and inspect `cssRules`. Set a class on the root, so styles stay in CSS.
11. Do not parse-test container query types, because browsers keep a container rule with an unknown prelude.
12. Do not test `CSS.registerProperty` for `@property`. Its support is a little wider.

Example:

```css
.legend {
  display: none;
  @supports at-rule(@function) {
    display: block;
  }
}
@container style(--probe: 1) or (not style(--probe: 1)) {
  .badge { outline: 2px solid; }
}
```

Fallback: use `at-rule()` only for at-rules newer than `at-rule()` itself, or when your targets have it. Feature test for `at-rule()`: `@supports at-rule(@media)`.

Support: Limited availability, as of 2026-11. Chrome and Edge 148 (2026-05), Firefox 157 (2026-09). Not in Safari.

See also: css/reduce-style-repetition, css/selector-atrule-combinations

## css/calculate-with-intrinsic-sizes

Use when: a layout size must be a content-driven size plus, minus or limited by another value.

Rules:

1. Use `calc-size()` only for arithmetic or a limit. For a plain transition to a keyword, use `interpolate-size: allow-keywords`.
2. Give a basis first: 1 intrinsic keyword, `any`, a nested `calc-size()`, or a length or percentage expression. `content` is valid only in `flex-basis`.
3. Write the calculation second. `size` is the resolved basis and is valid only there; without `size` the basis has no effect on the result.
4. Use 1 intrinsic value per call, because 2 cannot be interpolated.
5. Remember that a percentage in the calculation resolves against the container, not `size`. Adding one can overflow.
6. Prefer logical size properties, so writing modes work.
7. Put a plain keyword or length declaration directly before each `calc-size()` declaration, for old browsers.
8. When a panel collapses to 0, transition `visibility` with the size. This removes closed content from the tab order and from screen readers.
9. Change the size at once under reduced motion. A short opacity change can show the state.
10. Prefer a composited property when it can do the job. Size transitions do layout work in each frame.
11. Do not measure with JS to imitate the effect; it can force layout, and an instant change is fine.
12. Read `fit-content` as the available size, limited to the range from `min-content` to `max-content`.

Example:

```css
.drawer {
  inline-size: 0;
  overflow: hidden;
  visibility: hidden;
  transition: inline-size 0.3s, visibility 0.3s;
}
.drawer.open {
  inline-size: max-content;
  inline-size: calc-size(max-content, min(size + 20px, 30rem));
  visibility: visible;
}
@media (prefers-reduced-motion: reduce) {
  .drawer { transition: none; }
}
```

Fallback: the preceding declaration applies and the change is instant. Feature test: `@supports (inline-size: calc-size(auto, size + 0px))`, or `CSS.supports('inline-size', 'calc-size(auto, size + 0px)')`.

Support: `calc-size()` and `interpolate-size` Limited availability, as of 2026-11. Chrome and Edge 129 (2024-09). Not in Firefox or Safari.

See also: css/animate-to-intrinsic-sizes, css/css-layout

## css/child-state-based-styling

Use when: a container must look different because a control or link inside it is checked, focused or invalid.

Rules:

1. Put `:has()` on the container, with the child and its state pseudo-class as the argument.
2. Hold the variable parts of the look in custom properties on the container, so the state rule sets only those.
3. Use `:not(:has(...))` when the opposite state needs its own rule.
4. Anchor on the smallest component container. An anchor such as `body` causes more style recalculation.
5. Do not add script-managed modifier classes for a state that `:has()` can read.
6. Use a short transition of about 0.3 s for colour changes.

Example:

```html
<style>
  .plan {
    --edge: #767676;
    --fill: #ffffff;
    border: 2px solid var(--edge);
    background: var(--fill);
    color: #1a1a1a;
    transition: background 0.3s, border-color 0.3s;
  }
  .plan:has(:checked) { --edge: #0b5cad; --fill: #e8f1fb; }
</style>
<div class="plan">
  <label><input type="checkbox" name="plan"> Monthly report</label>
</div>
```

Fallback: none for decoration. For a critical effect, put a class-based copy of the state rule in `@supports not selector(:has(*))`, and let a small script toggle the class on `change`, `focus` or `blur` only if `CSS.supports('selector(:has(*))')` is false.

Support: `:has()` Baseline Widely available, Baseline since 2023-12-19, as of 2026-11. Chrome and Edge 105, Firefox 121, Safari 15.4.

See also: css/content-based-styling, css/style-parent-with-has

## css/content-based-styling

Use when: a component must change its layout because a given child element is present or absent.

Rules:

1. Give the container a base layout for the case without the child, so it is complete on its own.
2. Add a `:has(child)` rule on the container for the case with the child.
3. Keep `:not(:has(child))` for styles that belong only to the absent case.
4. Style the child itself with a normal descendant selector; `:has()` is not needed there.
5. Anchor on the component, not on `body`, to limit recalculation.
6. Do not add template logic for modifier classes when your targets have `:has()`.

Example:

```css
.teaser {
  display: flex;
  flex-direction: column;
  gap: 1rem;
}
.teaser:has(> img) {
  flex-direction: row;
  align-items: center;
}
.teaser > img { inline-size: 8rem; block-size: auto; }
```

Fallback: none for decoration. For a critical layout, put class-based rules in `@supports not selector(:has(*))`. Let the server or static generator add the class, because it knows the content. If it cannot, a script adds the class after load and after each insertion, only if `CSS.supports('selector(:has(*))')` is false.

Support: `:has()` Baseline Widely available, Baseline since 2023-12-19, as of 2026-11. Chrome and Edge 105, Firefox 121, Safari 15.4.

See also: css/child-state-based-styling, css/size-aware-styling

## css/css-layout

Use when: you select a layout mode, or fix overflow, alignment, scroll or viewport size problems.

Rules:

1. Select the first match: 1 axis, flex; alignment with outer tracks, subgrid; rows and columns, grid; long prose, multi-column; tight unequal heights, dense grid; overlay on a trigger, anchor positioning. Modes can nest.
2. Prefer intrinsic sizes, `fr`, `minmax()`, `aspect-ratio`, `place-*` and logical properties to fixed dimensions, because content changes.
3. Do not hide a layout fault with `overflow: hidden`. For the gap under an inline image, set a block-level display.
4. Flex: allow wrap, use the `flex` shorthand and `gap`, and push 1 item with an auto margin. `justify-self` has no effect there.
5. Flex: set `min-inline-size: 0` on items with long unbreakable content, so they can shrink. Set `flex-basis` or `inline-size`, not both; the basis wins. In a column, `justify-content` acts on the block axis.
6. Use `safe` with centred alignment, so overflow stays reachable. For tags, declare `flex-wrap: wrap`, then `balance`, to avoid a lone last item.
7. Do not reorder interactive items with `order`, reversed directions or dense packing; focus follows DOM order.
8. Grid: explicit tracks for a known count; else `repeat()` with `auto-fit` to stretch or `auto-fill` to keep empty tracks, with a 200 to 240px minimum. The container needs a definite inline size.
9. Name areas for page shells. `*-items` aligns in the track and `*-content` aligns the tracks.
10. Subgrid both axes only for a fixed child count. Else subgrid 1 axis and use implicit tracks on the other.
11. Container queries are for components, media queries for the page and preferences. `container-type: size` needs a definite block size or the box collapses. `block-size` is not a type. Container units without a container use the small viewport.
12. Use `popover` for non-modal and `showModal()` for modal overlays, never both at once. Keep 1 `position-area` fully logical or fully physical. Try flip-block, flip-inline, then both.
13. Use `overflow: auto`, not `scroll`; `clip` to cut without a scroller; `scrollbar-gutter: stable` to reserve space; `overscroll-behavior: contain` on nested scrollers, `chain` on a middle wrapper that passes scroll on without its own bounce.
14. Truncate lines with `display: -webkit-box`, vertical `-webkit-box-orient`, `-webkit-line-clamp` and `line-clamp`. The prefixed set is specified.
15. Use `dvh` for full-height mobile layouts and `100%` for full width; `100vw`, `100dvw` and `100svw` can include the scrollbar.

Example:

```css
.page {
  display: grid;
  grid-template: "head head" auto "side main" 1fr "foot foot" auto / 14rem minmax(0, 1fr);
  min-block-size: 100dvh;
}
.page > main { grid-area: main; display: grid; gap: 1rem; grid-template-columns: repeat(auto-fill, minmax(min(100%, 14rem), 1fr)); }
.card { display: grid; grid-row: span 2; grid-template-rows: auto 1fr; grid-template-rows: subgrid; }
```

Fallback: declare normal tracks before `subgrid` and `wrap` before `balance`. Use an absolute position outside `@supports (anchor-name: --x)`. Put multi-column outside a support test for masonry, and do not depend on masonry.

Support (as of 2026-11): subgrid Widely, 2023-09-15. Size container queries Widely, 2023-02-14. `<dialog>` Widely, 2022-03-14. Popover Newly, 2025-01-27. `scrollbar-gutter` Newly, 2024-12-11. Small, large and dynamic viewport units Widely, 2022-12-05. Anchor positioning Limited: Chrome and Edge 157 (2026-11), Safari 27 (2026-09), not Firefox. `flex-wrap: balance` Limited: Chrome 150 (2026-06), Edge 150 (2026-07). Grid lanes Limited: Safari 27.2 (2026-10). Unprefixed `line-clamp`: no browser.

See also: css/responsive-design, css/size-aware-styling, css/fluid-scaling, css/overflow-clipping-control, css/calculate-with-intrinsic-sizes, ui-behaviors/swipe-to-reveal, ui-atoms/single-line-overflow, visual-design/customize-scrollbar-color-and-thickness

## css/css

Use when: you write or review a stylesheet for maintainability.

Rules:

1. State each design fact in 1 place. Prefer `currentColor`, `inherit`, `em` and container units to new variables. Repeated text is fine when it is not a repeated decision.
2. Use logical properties for what must flip in right-to-left text, and physical ones for what must not.
3. Control priority with declared layers, for example reset, base, theme, components, utilities. Do not rely on a naming scheme for specificity.
4. Put incidental filters and overridable defaults in `:where()`, which adds no specificity.
5. Use keywords for intent, such as `transition: inherit` on a child that follows its parent, or `initial` for a reset.
6. Style a parent from child state with `:has()`. It cannot contain `:has()` or a pseudo-element.
7. Use `:nth-child(An+B of S)` to count only matching siblings.
8. Group a possibly unsupported pseudo-class with its substitute class in `:is()` or `:where()`, which forgive unknown selectors. They do not accept pseudo-elements.
9. Exclude states with `:not()`, so rule order does not matter. Overrides are right for a specialised variant.
10. Use `revert-layer` to undo a layered value without a copy of the old one.
11. Use `@scope` with a lower limit to exclude nested subtrees, or when the nearest of several ancestors must win.
12. Reset named element types, not `*`. A universal reset blocks lower layers and components without `!important`.
13. Keep non-trivial style values out of inline styles, so the cascade can work.
14. Build tokens in up to 4 tiers: literal, semantic, general UI, component. Use fewer for small work and keep existing names.
15. Account for dark mode, forced colours, viewport size, and touch, keyboard and pointer input.

Example:

```css
@layer reset, base, theme, components, utilities;
@layer theme {
  :root { --blue-60: #0b5cad; --action: var(--blue-60); }
}
@layer components {
  @scope (.note) to (.note-body) {
    :scope { border-inline-start: 0.25em solid currentColor; }
    :where(h2) { color: var(--action); }
  }
}
```

Fallback: treat `corner-shape: squircle` as an enhancement of `border-radius`, with `@supports (corner-shape: squircle)`. Other features here: test each with `@supports`.

Support: no Baseline data for this topic as a whole, as of 2026-11. Check each feature.

See also: css/child-state-based-styling, css/content-based-styling, css/responsive-design, visual-design/dark-mode, visual-design/color, visual-design/browser-ui-theming, visual-design/typography, visual-design/visual-effects, accessibility/accessibility

## css/design-token-reactivity

Use when: a high-level token such as density must change the styles of many descendants.

Rules:

1. Set the token as a custom property on an ancestor. Registration is not necessary.
2. Query the value with `@container style(--name: value)` and style descendants in it.
3. Leave `container-type` out; style queries do not need it. Add `container-name` to bind a query to a given ancestor.
4. Style descendants only, because the element that holds the token cannot match its own query.
5. Do not use style queries for a core feature that must work in browsers without them.

Example:

```css
.list-compact { --density: compact; }
.list-roomy { --density: roomy; }
.row { padding: 16px; }
@container style(--density: compact) {
  .row { padding: 8px; }
}
@container style(--density: roomy) {
  .row { padding: 24px; }
}
```

Fallback: for core features use a data attribute and zero-specificity `:where([data-density="compact"]) .row` rules, with the style queries after them at equal specificity. Limit: nested containers with different values follow rule order, not the nearest ancestor. CSS feature test: set a marker property on the root and query that it exists. JS feature test: a style query sets a marker on the body; read it with `getComputedStyle(document.body).getPropertyValue()`. Do not test for `CSSContainerRule`; it is older than style queries.

Support: container style queries Baseline Newly available since 2026-05-19, as of 2026-11. Chrome and Edge 111, Firefox 151, Safari 18.

See also: css/usage-aware-component-variations, css/selector-atrule-combinations

## css/dynamic-sibling-styling

Use when: each sibling needs a value that depends on its position or on the number of siblings.

Rules:

1. Count from 1: `sibling-index()` starts at 1, and `sibling-count()` includes the element itself.
2. For even hue steps, divide the full circle by the count and multiply by the index.
3. For a symmetric fan, take half of (count + 1) as the centre and multiply the distance from it by a step angle.
4. For a circle, get an angle from index and count, then multiply cosine and sine by a radius. Put all items at 1 common centre.
5. Start a fallback index at 1 too, so both paths give the same result.
6. Keep the native functions inside a support block. In an unsupporting browser they make the used custom property value invalid.

Example:

```css
.fan > * {
  --i: var(--index, 1);
  --n: var(--count, 1);
  background: hsl(calc(360deg / var(--n) * var(--i)) 70% 85%);
  rotate: calc((var(--i) - (var(--n) + 1) / 2) * 10deg);
}
@supports (top: calc(sibling-index() * 1px)) {
  .fan > * { --i: sibling-index(); --n: sibling-count(); }
}
```

Fallback: if this test is false, a script supplies the 2 properties that the CSS reads.

```js
if (!CSS.supports('top: calc(sibling-index() * 1px)')) {
  for (const parent of document.querySelectorAll('.fan')) {
    [...parent.children].forEach((item, i, all) => {
      item.style.setProperty('--index', String(i + 1));
      item.style.setProperty('--count', String(all.length));
    });
  }
}
```

Support: Baseline Newly available since 2026-08-18, as of 2026-11. Chrome and Edge 138, Firefox 154, Safari 26.2.

See also: ui-behaviors/dynamic-sibling-animations, visual-design/complex-shapes

## css/fluid-scaling

Use when: text size and spacing in a component must scale with the size of its container.

Rules:

1. Set `container-type: inline-size` on a wrapper. `size` also needs explicit dimensions.
2. Use `cqi` (1% of inline size) and `cqb` (1% of block size) on descendants. No `@container` rule is necessary.
3. Put each fluid font size in `clamp()` with font-relative limits, so it stays readable.
4. Keep the maximum at or below 2.5 times the minimum, so text can zoom to 200% (WCAG 1.4.4, AA).
5. Make sure the container does not shrink when the user zooms, because the text would shrink with it.

Example:

```css
.promo { container: promo / inline-size; }
.promo h2 { font-size: clamp(1rem, 0.5rem + 4vw, 2.5rem); }
@supports (font-size: 1cqi) {
  .promo h2 { font-size: clamp(1rem, 0.5rem + 6cqi, 2.5rem); }
  .promo p { padding-inline: clamp(0.5rem, 4cqi, 2rem); }
}
```

Fallback: declare the viewport clamp first and replace it in `@supports (font-size: 1cqi)`. The fallback text scales with the screen, so test it.

Support: size container queries Baseline Widely available, Baseline since 2023-02-14, as of 2026-11. Chrome and Edge 105, Firefox 110, Safari 16.

See also: css/size-aware-styling, css/responsive-design, accessibility/respect-os-text-scale

## css/individual-transform-properties

Use when: 1 part of a transform must change or animate while other parts stay.

Rules:

1. Use `translate`, `rotate` and `scale` to change 1 part without a copy of the rest.
2. Expect the fixed order `translate`, `rotate`, `scale`, then `transform`. Source order has no effect, so use `transform` functions for a different order.
3. Expect the properties to combine with `transform`: a scale of 2 with a transform scale of 3 gives 6.
4. If a state will transform an element later, set an identity value (0px, 0deg, 1) in the base rule. `none` creates no stacking context and the identity value does, so nothing jumps at the change. Check this per property.

Example:

```css
@keyframes bob {
  from { translate: 0 0; }
  to { translate: 0 -6px; }
}
.tile {
  scale: 1;
  transition: scale 0.2s;
  animation: bob 2s ease-in-out infinite alternate;
}
.tile:hover { scale: 1.05; }
@media (prefers-reduced-motion: reduce) {
  .tile { animation: none; transition: none; }
}
```

Fallback: in `@supports not (translate: 0px)`, write the full `transform` list in each state.

Support: Baseline Widely available, Baseline since 2022-08-05, as of 2026-11. Chrome and Edge 104, Firefox 72, Safari 14.1.

See also: ui-behaviors/motion, performance/overview

## css/overflow-clipping-control

Use when: content must be cut at an exact box edge, or child shadows must stay visible outside a clipped box.

Rules:

1. Set `overflow: clip` first. `overflow-clip-margin` has no effect on a block container with `hidden`, `auto` or `scroll`.
2. Choose the edge: `padding-box` is the default, `content-box` follows the matching inner corner curve, and `border-box` lets content reach under a translucent border.
3. Add a length to move the edge outward, for example 15px for a shadow. Layout does not change. A box edge and a length can combine.
4. Use `content-box` on a padded rounded container to get nested curves without radius arithmetic.
5. Do not use `clip` on an element that a script must scroll; it stops all scrolling.
6. Expect replaced elements (`<img>`, `<video>`, `<canvas>`) to have `overflow: clip` and a content-box edge by default.
7. Test a sticky child. `clip` makes no scroll container, so the child sticks to the next scroller.

Example:

```css
.frame {
  overflow: hidden;
  padding: 0.75rem;
  border-radius: 1.5rem;
}
@supports (overflow-clip-margin: content-box) {
  .frame { overflow: clip; overflow-clip-margin: content-box; }
}
.frame > img { display: block; inline-size: 100%; object-fit: cover; }
```

Fallback: base `overflow: hidden` when cut edges matter, or `overflow: visible` when shadows or badges must not be cut. Set the clip and its margin together in `@supports (overflow-clip-margin: content-box)`, or in a test of the length form.

Support: `overflow: clip` Widely available, Baseline since 2022-09-12. `overflow-clip-margin` Limited: full support only in Firefox 148 (2026-02), as of 2026-11.

See also: css/css-layout, visual-design/complex-shapes

## css/reduce-style-repetition

Use when: the same parameterised value logic repeats in many declarations.

Rules:

1. Start function and parameter names with 2 hyphens, and call the function by its name.
2. Declare parameter types and a return type, so wrong input is rejected. Use `type()` for several permitted types.
3. Write a default after a colon.
4. Put the default `result` first and conditional results after it. `result` does not return at once; the last matching one wins.
5. Treat parameters and properties in the body as local.
6. Use a function only for repeated or complex logic. If no runtime value is involved, a preprocessor does the work once at build time.

Example:

```css
@function --fade(--from <color>, --to <color>, --angle <angle>: 90deg) returns <image> {
  result: linear-gradient(var(--angle), var(--from), var(--to));
}
@function --columns() {
  result: 1fr;
  @media (min-width: 800px) {
    result: repeat(3, 1fr);
  }
}
.banner {
  background: #0b5cad;
  background: --fade(#0b5cad, #063a6e);
}
.grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(14rem, 1fr));
  grid-template-columns: --columns();
}
```

Fallback: a plain declaration before each call; the feature test `@supports (color: --fade(red, blue))` covers larger blocks. For wide support, use a preprocessor.

Support: Limited availability, as of 2026-11. Chrome and Edge 139 (2025-08). Not in Firefox or Safari.

See also: css/atrule-support-conditionals, css/css

## css/responsive-design

Use when: a page or component must adapt to viewport and container size.

Rules:

1. Adapt components with container queries, not viewport queries, so they work in any slot.
2. Use dynamic viewport units in place of `vh` and `vw`, because mobile browser bars appear and disappear.
3. Reserve space for images and video with `aspect-ratio`, to prevent layout shift (CLS).
4. Make fluid text with `clamp()` whose middle value adds a font-relative part and a viewport part.
5. Use font-relative limits with a maximum at or below 2.5 times the minimum. Viewport units do not grow with zoom, so this lets text reach 200% (WCAG 1.4.4).
6. Do not use `vw` alone for a font size, because zoom then has no effect.

Example:

```css
h1 { font-size: clamp(2rem, 1rem + 5vw, 4rem); }
.media { inline-size: 100%; aspect-ratio: 16 / 9; object-fit: cover; }
.hero { min-block-size: 60vh; min-block-size: 60dvh; }
.slot { container-type: inline-size; }
@container (min-width: 400px) {
  .slot > .item { display: flex; gap: 1rem; }
}
```

Fallback: declare `vh` before `dvh`, as in the example. Use the feature test `@supports (container-type: inline-size)` for container queries; the base layout must be complete without them.

Support: no Baseline data for this topic as a whole, as of 2026-11. See the sibling guides for each feature.

See also: css/size-aware-styling, css/css-layout, css/fluid-scaling

## css/selector-atrule-combinations

Use when: the same styles apply under a selector condition or an at-rule condition, and the rules would be repeated.

Rules:

1. Calculate the combined condition once: set 1 custom property on an ancestor from each selector and query.
2. Write the styles in style queries on that property, so they exist once.
3. Put the property on an ancestor of each styled element, because an element cannot match its own query.
4. Write exclusive states as a query and its negation.
5. For visibility utilities, use a negated query and hide with `!important`. Do not set a visible `display`; the original type is unknown.

Example:

```css
:root { --scheme: light; }
@media (prefers-color-scheme: dark) {
  :root { --scheme: dark; }
}
:root:has(meta[name="color-scheme"][content="light"]) { --scheme: light; }
:root:has(meta[name="color-scheme"][content="dark"]) { --scheme: dark; }
.card { background: #ffffff; color: #1a1a1a; }
@container style(--scheme: dark) {
  .card { background: #1a1a1a; color: #f2f2f2; }
}
@container not style(--scheme: dark) {
  .only-dark { display: none !important; }
}
```

Fallback: critical states cannot use style queries; write duplicate rules. For a non-critical state, put base styles outside the query and override in it. Feature test: set a marker property on the root and query that it exists.

Support: style queries Baseline Newly available since 2026-05-19, as of 2026-11. Chrome and Edge 111, Firefox 151, Safari 18.

See also: css/design-token-reactivity, css/atrule-support-conditionals, visual-design/dark-mode

## css/size-aware-styling

Use when: a component must change layout from the width that its container has.

Rules:

1. Declare the container on a wrapper and style its descendants in `@container`. An element cannot query itself.
2. Use `inline-size` for width. `size` needs explicit dimensions.
3. Make the small layout the default, such as a column, and change it at a threshold such as 400px. The base then needs no support.
4. Optional detail can be hidden by default and shown at a larger threshold such as 600px.

Example:

```css
.product-slot { container-type: inline-size; }
.product { display: flex; flex-direction: column; gap: 1rem; }
.product .specs { display: none; }
@container (min-width: 400px) {
  .product { flex-direction: row; }
}
@container (min-width: 600px) {
  .product .specs { display: block; }
}
```

Fallback: the stacked layout works everywhere. If a wide layout is needed, use a media query, then cancel it in `@supports (container-type: inline-size)` and let the container query decide.

Support: size container queries Baseline Widely available, Baseline since 2023-02-14, as of 2026-11. Chrome and Edge 105, Firefox 110, Safari 16.

See also: css/fluid-scaling, css/responsive-design, css/css-layout

## css/style-parent-with-has

Use when: a form group must show that a field in it is invalid.

Rules:

1. Style the nearest group with `:has(:user-invalid)`. An anchor on `body` costs more recalculation.
2. Treat group styling as emphasis only. Give each field its own visible error text.
3. Give an icon made with `content` a text alternative, so it is not read as a glyph.
4. Keep `aria-invalid` equal to `:user-invalid`, because the pseudo-class sets no ARIA.
5. Start each field at `aria-invalid="false"`. Without it, Firefox and Safari report an untouched required field as invalid at load; Chromium needs an explicit `"true"` after interaction.
6. Add the error id to `aria-describedby` only while the error shows, because hidden referenced text is still announced. Keep other ids.
7. Use 1 polite live region for the page. Announce about 500 ms after blur or change, with the field label. Error elements are not live regions.
8. After a failed submit, focus the first invalid field, and do not announce it again.
9. Update on `blur` and `invalid` in capture, because they do not bubble, and on `change`. Clear errors on `input`. After `reset`, update in a later task.
10. Do not overwrite an `aria-invalid="true"` that other code set. Clear the announcement of a corrected field.
11. Announce each error once, without `aria-hidden` content and with icon labels.

Example:

```html
<style>
  .group { border: 1px solid #767676; padding: 1rem; }
  .group:has(:user-invalid) { border-color: #b3261e; background: #fdeceb; }
  .group:has(:user-invalid) .mark::after { content: "!"; content: "!" / "Needs attention"; }
  .error { display: none; }
  input:user-invalid + .error { display: block; }
</style>
<section class="group">
  <h2>Contact <span class="mark"></span></h2>
  <label for="mail">Email</label>
  <input id="mail" type="email" required aria-invalid="false" data-error="mail-error">
  <p class="error" id="mail-error">Enter an email address.</p>
</section>
```

Fallback: without `CSS.supports('selector(:user-invalid)')`, record interaction and blur per field in a `WeakMap` and set a class only after both, or after `invalid`. Read `validity.valid`; `checkValidity()` fires `invalid`. Without `CSS.supports('selector(:has(*))')`, toggle a class on the group. Match each pseudo-class and its substitute class. The example shows the styling; the script is in accessibility/accessible-error-announcement.

Support: `:user-valid` and `:user-invalid` Widely available, Baseline since 2023-11-02, as of 2026-11. Chrome and Edge 119, Firefox 88, Safari 16.5. `:has()` since 2023-12-19.

See also: css/child-state-based-styling, forms/required-feedback, accessibility/accessible-error-announcement

## css/usage-aware-component-variations

Use when: components must select a variant from the semantic context around them, with context and component independent.

Rules:

1. Set a custom property on the context element that names the meaning, such as a featured surface.
2. Give each reacting component its own style query. The context does not name components, so both sides can grow.
3. Leave `container-type` out. The query does not match the element that sets the property.
4. Use style queries when the relation crosses a shadow boundary, where a descendant selector cannot reach.
5. Use a descendant selector for 1 fixed relation, and a size query for available space.
6. Use this for behaviour, such as a badge or a variant. For uniform value changes, use css/design-token-reactivity.

Example:

```css
.feature { --surface: featured; }
.button { border: 1px solid currentColor; background: transparent; color: #0b5cad; }
.badge { display: none; }
:where(.feature) .button { background: #0b5cad; color: #ffffff; }
:where(.feature) .badge { display: inline-block; }
@container style(--surface: featured) {
  .button { background: #0b5cad; color: #ffffff; }
  .badge { display: inline-block; }
}
```

Fallback: the `:where(.feature)` rules before the style queries. Specificity is equal, so the later style query wins where supported. Remove the selector rules when support is sufficient. Feature test: set a marker property on the root and query that it exists.

Support: style queries Baseline Newly available since 2026-05-19, as of 2026-11. Chrome and Edge 111, Firefox 151, Safari 18.

See also: css/design-token-reactivity, css/selector-atrule-combinations
