# Visual design guides

Support data is as of 2026-11. These guides cover platform use only; look is for the design direction.

## visual-design/adapt-scrollbar-to-contrast-preferences

Use when: a themed scrollbar must become clearer for users who ask for more contrast.

Rules:

1. Keep thumb and track colours in 2 custom properties on the scroller, so the contrast query changes only those.
2. Give the default thumb 3:1 against the track too (WCAG 1.4.11). The query does not excuse a weak default.
3. Do not animate `scrollbar-color`; a WebKit bug (311752) makes the bar flicker.
4. Do not mix the two APIs: a non-`auto` `scrollbar-color` (also inherited) or `scrollbar-width` disables the WebKit pseudo-elements.
5. Contrast the thumb with the container background too, because overlay scrollbars can have a transparent track.

Example:

```css
.log {
  --thumb: #5f6b7a;
  --track: #f1f3f5;
  background: #ffffff;
  overflow: auto;
  scrollbar-color: var(--thumb) var(--track);
}
@media (prefers-contrast: more) {
  .log { --thumb: #000000; --track: #ffffff; }
}
@supports not (scrollbar-color: auto) {
  .log::-webkit-scrollbar { inline-size: 12px; block-size: 12px; }
  .log::-webkit-scrollbar-thumb { background: var(--thumb); }
  .log::-webkit-scrollbar-track { background: var(--track); }
}
```

Fallback: optional. For a Widely-available target, use the `@supports not (scrollbar-color: auto)` block after the base rule. The pseudo-elements need an explicit size, 12px, or 8px for thin. If the base sets a thin width, set it to `auto` in the block.

Support: `scrollbar-color` Newly available, Baseline since 2025-12-12, as of 2026-11. Chrome and Edge 121, Firefox 64, Safari 26.2.

See also: visual-design/customize-scrollbar-color-and-thickness, visual-design/dark-mode, visual-design/color

## visual-design/apply-webgl-shaders

Use when: a GPU shader effect must apply to live, interactive HTML.

Rules:

1. Follow rules 1 to 5 and 9 to 14 of visual-design/expose-canvas-content-to-browser-features for setup, drawing and geometry. Read that guide first.
2. Use a `webgl2` context. Reserve level 0 with `texImage2D()` and null data, RGBA8 with unsigned bytes, in the captured size.
3. Reserve again only when the size changes, because this clears the texture. Do not use `texStorage2D()`, which cannot change size.
4. Set `TEXTURE_MIN_FILTER` to `LINEAR`, because the texture has no mipmaps.
5. Upload in the paint handler with `texElementSubImage2D()` and its width and height option, so the copy fills the texture at any canvas scale. Catch errors.
6. In an animation loop, call `requestPaint()` each frame, and upload only if `changedElements` is not empty, to save copies.
7. Limit the active area with `canvasClip` when only a part of the element is drawn, so hidden parts take no input.
8. Draw the scene, then call `updateElementGeometry()` with the `canvasTransform` matrix of that draw, so hit testing matches.

Example: none. The spec for this guide does not state the call signatures of `texElementSubImage2D()` and `updateElementGeometry()`. Read the current platform documentation for them before you write the code.

Fallback: feature test `'content' in HTMLCanvasElement.prototype`. If false, put the HTML above the canvas with CSS, or use the `three-html-render` polyfill and call `installHtmlInCanvasPolyfill()`.

Support: Limited availability, as of 2026-11. Chrome and Edge 157 (2026-11). Not in Firefox or Safari.

See also: visual-design/expose-canvas-content-to-browser-features, visual-design/interactive-content-in-3d-scenes, visual-design/export-html-media-from-canvas

## visual-design/browser-ui-theming

Use when: native controls, selection or scrollbars must match the design.

Rules:

1. Rebuild a native control only if CSS cannot do the job and the gain justifies the loss of semantics, keyboard, IME and assistive support.
2. Do not block selection of content text. Keep `user-select: none` for handles, toolbars and similar parts.
3. Use `accent-color` and `color-scheme` before a custom control, because they keep native behavior.
4. Give the scrollbar thumb 3:1 against the track. Keep `scrollbar-width: auto` unless there is another accessible way to scroll; a thin thumb is too small for some users.
5. Use `:user-invalid` and `:user-valid`, not `:invalid`, so errors do not show early. Exclude range inputs from broad input rules.
6. Meet 4.5:1 for text, 3:1 for large text (18pt, or 14pt bold) and 3:1 for adjacent non-text colours.
7. Style text fields and buttons as normal boxes. Use `<button>`, not `<input>` of type button, submit or reset, because it holds markup.
8. Give a textarea vertical resize. Use `resize: none` only with content sizing or a resize control.
9. For 1 of many in a dropdown, use `<select>` with `appearance: base-select`. For options on the page, use a radio or checkbox in a label with `:has(:checked)`.
10. Draw checkbox, radio and switch marks with `appearance: none` and generated content or a background. Sliders need the vendor thumb and track parts.

Example:

```html
<style>
  :root { color-scheme: light dark; accent-color: #0b5cad; }
  .choice { display: flex; gap: 0.5rem; border: 1px solid GrayText; padding: 0.75rem; }
  .choice:has(:checked) { border-color: Highlight; outline: 2px solid Highlight; }
  textarea { resize: vertical; field-sizing: content; }
  @supports (appearance: base-select) {
    select, ::picker(select) { appearance: base-select; }
  }
</style>
<label class="choice"><input type="radio" name="size" value="s"> Small</label>
<label class="choice"><input type="radio" name="size" value="l"> Large</label>
```

Fallback: these features degrade without code. Feature test for a styled select: `@supports (appearance: base-select)`.

Support: no Baseline data for this topic as a whole, as of 2026-11. Check each feature.

See also: visual-design/dark-mode, visual-design/customize-scrollbar-color-and-thickness, forms/select-branded, css/css

## visual-design/color

Use when: you select colours, check contrast or make tints.

Rules:

1. Add an icon, shape or text to each coloured control or state; colour is not the only signal (WCAG 1.4.1).
2. Meet 4.5:1 for text, and 3:1 for large text (24px, or 18.66px bold), icons, control boundaries, checkmarks and focus rings (WCAG 1.4.3, 1.4.11).
3. Use `prefers-contrast: more` only to strengthen colours that already pass.
4. Support light and dark, with `color-scheme` for browser UI.
5. Use system colours and a real border or outline for state and edges in forced colours. That mode replaces author colours and removes shadows and gradients, possibly `border-image` and background images. Printing often does too.
6. Use `forced-color-adjust: none` only where the colour is the information, and set text and background together.
7. Prefer existing tokens for tints, so the palette stays small.
8. Do not only change lightness in `lab`, `lch`, `oklab` or `oklch`. Browsers do not map the gamut, so the result can be wrong.
9. Mix with white or black `in oklab`, which stays in gamut but reduces saturation. Do not use `oklch` with neutrals: a Chromium bug (565837690) turns chroma below 0.02 red or pink.
10. Keep a lightness change combined with a mix at or below 30%.

Example:

```html
<style>
  :root { color-scheme: light dark; --bad: #b3261e; --bad-soft: color-mix(in oklab, var(--bad), white 85%); --edge: var(--bad); --ink: #1a1a1a; }
  .alert { border: 2px solid var(--edge); background: var(--bad-soft); color: var(--ink); padding: 1rem; }
  @media (forced-colors: active) {
    :root { --edge: CanvasText; --bad-soft: Canvas; --ink: CanvasText; }
  }
</style>
<p class="alert"><svg aria-hidden="true" width="16" height="16"><circle cx="8" cy="8" r="7" fill="currentColor"></circle></svg> Card declined. Check the number.</p>
```

Fallback: declare a fixed colour before `color-mix()` for browsers without it. Feature test: `@supports (color: color-mix(in oklab, red, white))`.

Support: no Baseline data for this topic as a whole, as of 2026-11. Check each feature.

See also: visual-design/contrast-color, visual-design/dark-mode, visual-design/visual-effects, accessibility/accessibility

## visual-design/complex-shapes

Use when: an element must have a free-form or soft-edged outline.

Rules:

1. Use a mask for partial transparency and textures, and `clip-path` for hard geometric edges.
2. Image masks use alpha: opaque shows and transparent hides. Cover the box and do not repeat.
3. An inline SVG mask uses luminance: white shows, black hides, grey is partial. `mask-type: alpha` changes this.
4. Use `maskContentUnits="objectBoundingBox"`, so mask coordinates run 0 to 1 and scale with the element.
5. Put prefixed properties before the standard ones only if your targets need them.
6. Keep content readable when masks do not work.

Example:

```html
<style>
  .blob {
    -webkit-mask-image: url("#soft-blob");
    mask-image: url("#soft-blob");
  }
</style>
<svg width="0" height="0" aria-hidden="true">
  <mask id="soft-blob" maskContentUnits="objectBoundingBox">
    <circle cx="0.4" cy="0.5" r="0.4" fill="white"></circle>
    <circle cx="0.75" cy="0.5" r="0.25" fill="#888"></circle>
  </mask>
</svg>
<img class="blob" src="/coast.jpg" alt="Coast at dusk" width="400" height="300">
```

Fallback: without masks the box is a rectangle. Feature test that both forms are missing, to add a rounded inset: `@supports not ((mask-image: none) or (-webkit-mask-image: none)) { .blob { clip-path: inset(0 round 1rem); } }`.

Support: Masks Widely available, Baseline since 2023-12-07, as of 2026-11. Chrome and Edge 120, Firefox 53, Safari 15.4.

See also: visual-design/shaped-cutouts, visual-design/visually-texture-content

## visual-design/contrast-color

Use when: text must stay readable on a background that is not known in advance.

Rules:

1. Set `color` to `contrast-color()` of the same property that sets the background, so they cannot drift. The result is black or white.
2. Give it a solid colour, and do not use it for the background itself.
3. Do not write separate text colours per state on a dynamic background; the function follows it.
4. Change only the surface property per theme.

Example:

```css
.badge {
  --surface: #ffd166;
  background: var(--surface);
  color: #000000;
}
@supports (color: rgb(from red r g b)) {
  .badge {
    --step: max(0, sign(0.17913 - y));
    color: color(from var(--surface) xyz-d65 calc(var(--step) * 0.9505) calc(var(--step) * 1) calc(var(--step) * 1.089));
  }
}
@supports (color: contrast-color(red)) {
  .badge { color: contrast-color(var(--surface)); }
}
```

Fallback: known background: a fixed colour. Unknown: the relative XYZ D65 form above is the best CSS option; it gives white when threshold 0.17913 minus `y` is positive, else black. Feature test: `@supports (color: contrast-color(red))`. Other options:

- A text stroke with `paint-order: stroke fill`, so letters do not get thin, or a `text-shadow`.
- A 40% black overlay under a separate text element.
- An SVG filter on a text span: luminance weights 0.2126, 0.7152, 0.0722, dilate 2, slope -255 with intercept 128, then composite in source. It must be in the document for some Safari versions (WebKit bug 320118).

Support (as of 2026-11): `contrast-color()` Newly, 2026-04-10 (Chrome and Edge 147, Firefox 146, Safari 26). Relative colours Newly, 2024-09-16. `paint-order` Widely, 2024-03-22. Text stroke Widely, 2017-04-05. SVG filters Widely, 2015-07-29.

See also: visual-design/color, visual-design/dark-mode

## visual-design/custom-text-decorations

Use when: underlines or outlines around text need a custom look or motion.

Rules:

1. Use native decoration for a line along text. It wraps, follows font metrics and skips descenders.
2. Use a real `<a href>` for a link. Underlined non-links must not look like links.
3. Thickness is 0.06 to 0.1em for body, 0.1 to 0.15em for headings, at least 1px. Offset is 0.15 to 0.25em, more for dotted and wavy. Put defaults in `:where()`, so they are easy to override.
4. Use solid for links, dotted for terms and wavy for errors. A softer colour can become full on hover and focus.
5. Leave `text-decoration-skip-ink` at `auto` for Latin; use `all` for ideographic or mixed text and `none` for thick decorative lines.
6. Declare `text-decoration-skip-spaces` only to decorate padding (`none`) or separate words (`all`). The default is `start end`.
7. Use `text-decoration-inset` with positive values to trim and negative to extend. For a reveal, trim the end by 100% and move to 0 in 150 to 300ms on hover and `:focus-visible`, only with motion permission. The line stays visible otherwise.
8. For a shape that decoration cannot draw, use a pseudo-element with `border-shape`, revealed by an inset clip of about 0.6s.
9. For a gradient outline, use a transparent border, a gradient and `background-clip: border-area`. `border-shape` changes only the border, not the background. For corners only, use `corner-shape` with `border-radius`.
10. Show focus by colour or background on clipped elements, because `clip-path` cuts focus rings.

Example:

```css
:where(a[href]) {
  text-decoration: underline solid color-mix(in oklab, currentColor, transparent 40%) max(1px, 0.08em);
  text-underline-offset: 0.2em;
}
a[href]:is(:hover, :focus-visible) { text-decoration-color: currentColor; text-decoration-thickness: max(2px, 0.12em); }
@media (prefers-reduced-motion: no-preference) {
  .reveal { text-decoration-inset: 0 100%; transition: text-decoration-inset 0.2s; }
  .reveal:is(:hover, :focus-visible) { text-decoration-inset: 0 0; }
}
```

Fallback: skip and inset need none. For `border-area`, use an opaque padding-box layer over the gradient on a flat surface, else a masked pseudo-element ring; the native form goes in `@supports (background-clip: border-area)`. For `border-shape`, test `@supports (border-shape: circle(50%))`; use an even-odd clip of 2 polygons when the shape has meaning, or a straight line for an underline.

Support (as of 2026-11): skip-ink `all` Newly, 2026-05-07. `border-area` Limited: Chrome 150 (2026-06), Edge 150 (2026-07), Safari 18.2. `border-shape` Limited: Chrome and Edge 147 (2026-04). Inset and skip-spaces: no data.

See also: visual-design/typography, visual-design/complex-shapes, ui-behaviors/motion

## visual-design/customize-scrollbar-color-and-thickness

Use when: a scroll container needs a custom scrollbar.

Rules:

1. Set the properties on the scroll container. The first colour is the thumb and the second the track.
2. Use 1 custom property per colour, so a fallback can share them.
3. Give the thumb 3:1 against the track, and against the container where the track can be transparent (WCAG 1.4.11).
4. Use `scrollbar-width: none` only with another visible way to scroll. It hides the bar, but scrolling stays possible.
5. Keep `scrollbar-width: auto` unless another accessible way to scroll exists; a thin thumb is hard to hit.

Example:

```css
.sidebar {
  --thumb: #44546a;
  --track: #eef1f4;
  overflow: auto;
  scrollbar-color: var(--thumb) var(--track);
}
@supports not (scrollbar-color: auto) {
  .sidebar::-webkit-scrollbar { inline-size: 12px; block-size: 12px; }
  .sidebar::-webkit-scrollbar-thumb { background: var(--thumb); }
  .sidebar::-webkit-scrollbar-track { background: var(--track); }
}
```

Fallback: WebKit pseudo-elements in `@supports not (scrollbar-color: auto)`, with an explicit size (12px, or 8px for thin). If the base sets a thin width, reset it to `auto` in the block, because a non-`auto` width disables the pseudo-elements.

Support (as of 2026-11): `scrollbar-width` Newly, 2024-12-11 (Chrome and Edge 121, Firefox 64, Safari 18.2). `scrollbar-color` Newly, 2025-12-12 (Safari 26.2).

See also: visual-design/adapt-scrollbar-to-contrast-preferences, visual-design/browser-ui-theming, css/css-layout

## visual-design/dark-mode

Use when: a site must support light and dark colours.

Rules:

1. Put `<meta name="color-scheme" content="light dark">` in the head. It reduces a wrong-colour flash, not in all cases.
2. Set `color-scheme: light dark` on the root, not only on the body; the root controls viewport scrollbars and canvas.
3. Keep raw light and dark values in separate properties, and make the token with `light-dark()`.
4. Optionally use softer or stronger pairs when the OS setting differs from the page scheme.
5. Set the accent for browser controls. Chromium and Firefox select a contrasting mark; Safari can keep a white or black mark and change the accent, so test both schemes there.
6. Set scrollbar colours with 3:1 thumb contrast, and do not animate them (WebKit bug 311752).
7. Give `light-dark()` 2 values of 1 type. Use a wrapped colour image when 1 is an image.
8. Listen for `change` in a script that reads the preference, or it goes stale.
9. A toggle is optional, and belongs in settings on most sites.
10. On a subtree with a different scheme, declare inherited colour properties again, also with the same tokens.
11. Pass the theme to an iframe by URL parameter or `postMessage()`: Chrome and Firefox pass the embedder's scheme, but Safari uses the OS setting. An embed must document the parameter.

Example:

```html
<head>
  <meta name="color-scheme" content="light dark">
  <title>Notes</title>
  <style>
    :root { color-scheme: light dark; --paper-l: #ffffff; --paper-d: #16181c; --ink-l: #1a1a1a; --ink-d: #f2f2f2; --paper: var(--paper-l); --ink: var(--ink-l); }
    @media (prefers-color-scheme: dark) { :root { --paper: var(--paper-d); --ink: var(--ink-d); } }
    @supports (color: light-dark(white, black)) { :root { --paper: light-dark(var(--paper-l), var(--paper-d)); --ink: light-dark(var(--ink-l), var(--ink-d)); } }
    body { background: var(--paper); color: var(--ink); }
  </style>
</head>
```

Fallback: the feature test and preference query above. Images: use `image-set()` where a property holds an unsupported MIME `type()` for the inactive option and an empty value, not an empty string, for the active one; only the selected file loads. It does not follow a subtree scheme, so a toggle flips both properties. Few images: 1 property each. In place of `image()`, use a 1-colour gradient, with positions 0 and 100% for wider support.

Support (as of 2026-11): `color-scheme` Widely, 2022-02-03. `light-dark()` Newly, 2024-05-13. Its images Newly, 2026-09-14 (Chrome 150, Edge 150, Firefox 150, Safari 27). `scrollbar-color` Newly, 2025-12-12. `accent-color` Limited (Chrome and Edge 93, Firefox 92, Safari 26.2). Single-stop gradient Newly, 2025-04-04. `image()`: no browser.

See also: visual-design/color, ui-components/dark-mode-toggle, ui-atoms/component-color-scheme, css/selector-atrule-combinations

## visual-design/equal-width-text-lines

Use when: each line of a heading must fill the container width.

Rules:

1. Put each forced line in a block span with no wrap, and `text-fit` on the heading. Free lines need no span.
2. Use `per-line-all`. `per-line` skips the last line and lines before a forced break, so it can scale nothing.
3. Prefer `grow` with a minimum font size; `grow` and `shrink` do not combine. Always set a limit such as 300%.
4. Set an inline size on the container. Intrinsic size does not change with `text-fit`, so a content-sized container gets no effect.
5. Use a line height of 1 or less. Computed `font-size` does not change, so `em` spacing does not scale.
6. With all lines forced, trim each line box and use flex or grid gap. With free lines, do not trim; use line height and balanced or pretty wrapping.
7. Make lines differ clearly in length, with short forced lines for the important words. Capitals help in Western scripts. Larger text also looks bolder, with no correction.

Example:

```html
<style>
  .poster { inline-size: 100%; display: grid; gap: 0.5rem; font-size: 2rem; line-height: 1; text-fit: grow per-line-all 300%; }
  .poster span { display: block; white-space: nowrap; text-box: trim-both cap alphabetic; }
</style>
<h1 class="poster"><span>OPEN</span> <span>ALL SUMMER LONG</span></h1>
```

Fallback: feature test `CSS.supports('text-fit', 'grow per-line-all 300%')`. If false, make the spans `fit-content`, remove old scales, read all widths, then write all font sizes, limited to the same percentage, again on resize with `ResizeObserver`. Mixed reads and writes cause a reflow per line. For free lines, use a balanced heading with `clamp(2rem, 1rem + 5cqi, 5rem)`.

Support (as of 2026-11): `text-fit` Limited: Chrome 150 (2026-06), Edge 150 (2026-07). `text-box` Limited: Chrome and Edge 133, Safari 18.2. `balance` Newly, 2024-05-13.

See also: visual-design/precise-text-alignment, visual-design/improve-text-layout-and-legibility, css/fluid-scaling

## visual-design/export-html-media-from-canvas

Use when: rendered HTML must be saved as an image or recorded as video.

Rules:

1. Follow rules 1 to 13 of visual-design/expose-canvas-content-to-browser-features for setup, drawing and geometry.
2. Use the normal canvas exports (`toDataURL()`, `toBlob()`, `captureStream()`). The HTML is part of the output.
3. For an image, make a link with a download name and the data URL, then activate it.
4. Put no cross-origin content in the canvas; it is not supported.
5. Make the resize observer outside the paint handler, or it leaks.

Example:

```html
<canvas id="card" content="drawable"><input drawable aria-label="Name" value="Ada"></canvas>
<button id="save" type="button">Save PNG</button>
<script type="module">
  const canvas = document.querySelector('#card');
  if ('content' in HTMLCanvasElement.prototype) {
    const context = canvas.getContext('2d');
    const input = canvas.querySelector('input');
    new ResizeObserver(([entry]) => {
      canvas.width = Math.round(entry.contentBoxSize[0].inlineSize * devicePixelRatio);
      canvas.height = Math.round(entry.contentBoxSize[0].blockSize * devicePixelRatio);
      canvas.requestPaint();
    }).observe(canvas);
    canvas.onpaint = () => {
      context.reset();
      context.drawElementImage(input, 10, 10);
    };
    document.querySelector('#save').addEventListener('click', () => {
      Object.assign(document.createElement('a'), { download: 'card.png', href: canvas.toDataURL('image/png') }).click();
    });
  }
</script>
```

Fallback: feature test `'content' in HTMLCanvasElement.prototype`. If false, use a capture library (`html2canvas`, `dom-to-image`, `snapdom`), a DOM mutation recorder (`rrweb`) for video, or a message that export is not available.

Support: Limited availability, as of 2026-11. Chrome and Edge 157 (2026-11). Not in Firefox or Safari.

See also: visual-design/expose-canvas-content-to-browser-features, visual-design/apply-webgl-shaders

## visual-design/expose-canvas-content-to-browser-features

Use when: canvas content must work with screen readers, find, translation, indexing and print. This guide holds the common rules for HTML in canvas.

Rules:

1. Test support before use.
2. Put `content="drawable"` on the canvas and `drawable` on each element you draw, also direct children. An element includes its subtree, except nested drawable elements.
3. Size the canvas grid to device pixels with 1 resize observer: the device pixel box if available, else content box times `devicePixelRatio`, rounded. Then request a paint.
4. Draw only in the paint handler; an element can be drawn only after the canvas painted it.
5. `captureElementImage()` gives grid-pixel width and height. Round up, then close it. It throws before the first paint record: request a paint and retry on the next event. Ignore size 0.
6. 2D: reset the context, then `drawElementImage(element, x, y)`, from the border box, before CSS transforms.
7. WebGL: see visual-design/apply-webgl-shaders rules 2 to 5.
8. WebGPU: texture usage needs `COPY_DST`, `RENDER_ATTACHMENT` and `TEXTURE_BINDING`, for example in `rgba8unorm`. Pass `size`, or a larger element is cut. On size change, destroy and remake the texture and rebuild bind groups. Wrong usage is a validation error, not an exception.
9. In an animation loop, request a paint each frame, and redraw or upload only for `changedElements`.
10. Register geometry: hit testing works only for elements drawn by 2D or registered. Others are in the accessibility tree without a position.
11. 2D registers geometry itself. For several drawings of 1 element, set `preserveElementGeometry` and register by hand.
12. 3D matrix: border box to canvas, both in CSS px. Multiply viewport, model-view-projection and normalisation in that order. Normalisation scales by 1/width and -1/height and centres the origin. The viewport moves to the canvas centre and scales by half its size with y flipped. The browser divides perspective.
13. Registration moves the element to the top of hit order unless `preserveHitTestOrder` is set. Call `clearElementGeometry()` when you hide it.
14. No cross-origin content, which is not supported.

Example:
```html
<canvas id="stage" content="drawable"><form drawable><p>Get updates</p><label>Email <input type="email" name="email"></label><button>Join</button></form></canvas>
<script type="module">
  const canvas = document.querySelector('#stage');
  if ('content' in HTMLCanvasElement.prototype) {
    const context = canvas.getContext('2d');
    canvas.onpaint = () => { context.reset(); context.drawElementImage(canvas.firstElementChild, 0, 0); };
    new ResizeObserver(([entry]) => {
      const box = entry.devicePixelContentBoxSize?.[0];
      const { inlineSize, blockSize } = box ?? entry.contentBoxSize[0];
      const ratio = box ? 1 : devicePixelRatio;
      Object.assign(canvas, { width: Math.round(inlineSize * ratio), height: Math.round(blockSize * ratio) });
      canvas.requestPaint();
    }).observe(canvas);
  }
</script>
```

Fallback: feature test `'content' in HTMLCanvasElement.prototype`. If false, put the HTML above the canvas with CSS, or use the `three-html-render` polyfill with `installHtmlInCanvasPolyfill()`.

Support: Limited availability, as of 2026-11. Chrome and Edge 157 (2026-11). Not in Firefox or Safari.

See also: visual-design/apply-webgl-shaders, visual-design/export-html-media-from-canvas, visual-design/interactive-content-in-3d-scenes

## visual-design/improve-text-layout-and-legibility

Use when: headings or paragraphs break into ugly lines.

Rules:

1. Use `balance` for short blocks: headings, table headers, quotes. Text past about 6 lines in Chromium and 10 in Firefox wraps normally.
2. Use `pretty` for paragraphs, list items and block quotes of 3 lines or more. Chromium looks at about the last 4 lines; others can look at all.
3. Leave `wrap` as the fast default.
4. Do not set either on all elements; `balance` costs most, `pretty` less.
5. Avoid `balance` on elements with a visible box. It does not change the box width, so empty space appears.

Example:

```css
:where(h1, h2, h3, th) { text-wrap: balance; }
:where(p, li, blockquote) { text-wrap: pretty; }
```

Fallback: none needed; the default wrap applies. Feature test: `@supports (text-wrap: pretty)`. A JS library is slow, so use one only for critical cases.

Support (as of 2026-11): `balance` Newly, 2024-05-13 (Chrome and Edge 114, Firefox 121, Safari 17.5). `pretty` Limited: Chrome and Edge 117, Safari 26; not Firefox.

See also: visual-design/typography, user-experience/form-factor-adaptation

## visual-design/interactive-content-in-3d-scenes

Use when: a 3D scene must hold HTML that users can click, select and type in.

Rules:

1. WebGL and WebGPU: follow rules 1 to 5 and 7 to 14 of visual-design/expose-canvas-content-to-browser-features. The elements stay in the DOM, so no ray casting or custom event code is necessary.
2. Register geometry with the same matrix as the draw, after each frame that moves it, so input hits what is seen.
3. Three.js: make the geometry and a `MeshStandardMaterial`, and set `material.map` to an `HTMLTexture` of the element. Three.js puts the element in its canvas and writes both attributes itself.
4. Connect an `InteractionManager` to renderer and camera, and add the mesh. Update it in each frame before the render.
5. Keep the canvas size equal to device pixels, so text stays sharp.

Example: none. The spec for this guide does not state the import paths and call signatures of `HTMLTexture` and `InteractionManager`. Read the current Three.js documentation for them before you write the code.

Fallback: feature test `'content' in HTMLCanvasElement.prototype`. If false, put the HTML above the canvas with CSS, or use the `three-html-render` polyfill.

Support: Limited availability, as of 2026-11. Chrome and Edge 157 (2026-11). Not in Firefox or Safari.

See also: visual-design/expose-canvas-content-to-browser-features, visual-design/apply-webgl-shaders

## visual-design/precise-text-alignment

Use when: text must align exactly with icons, padding or top edges.

Rules:

1. Trim with `text-box: trim-both cap alphabetic` for badges, buttons and labels. Padding then equals the visible gap.
2. Put it on the text element itself; it does not inherit.
3. State both edges also with `trim-start`, unless the edge is `text`.
4. Use `ex` when lowercase alignment matters more.
5. Use `line-height` for the inner lines, because only the first and last are trimmed.
6. Do not use it on long body text or on all elements.

Example:

```html
<style>
  .action { display: inline-flex; align-items: center; gap: 0.5rem; padding: 0.75rem 1rem; }
  .action span { text-box: trim-both cap alphabetic; }
</style>
<button class="action" type="button">
  <svg aria-hidden="true" width="16" height="16"><path d="M2 8h12M8 2v12" stroke="currentColor"></path></svg>
  <span>Add item</span>
</button>
```

Fallback: old browsers ignore it and keep normal leading, so no code is needed. Feature test: `@supports (text-box: trim-both cap alphabetic)`.

Support: Limited availability, as of 2026-11. Chrome and Edge 133 (2025-02), Safari 18.2 (2024-12). Not in Firefox.

See also: visual-design/equal-width-text-lines, visual-design/typography

## visual-design/shaped-cutouts

Use when: a card or image needs a notch or a curved cutout.

Rules:

1. Mask images and decoration directly. Do not mask an element with text, because text can be cut.
2. For a card with text, keep the text in an unmasked box and mask an empty neighbour with the same background.
3. Put `drop-shadow()` on the parent, so it follows the combined shape.
4. Use bounding-box units, and extend a cut path a little past the edge (for example 1.1) to prevent a thin line.
5. White shows and black hides, unless the mask type is alpha.
6. For a simple notch, use a radial gradient at the edge, transparent to 20px and opaque from 21px, with padding so content clears it.
7. Hide the defining SVG from layout and assistive technology; it is only a definition.

Example:

```html
<style>
  .ticket { display: flex; filter: drop-shadow(0 2px 6px rgb(0 0 0 / 0.3)); }
  .ticket-body { flex: 1; padding: 1rem; background: #ffffff; color: #1a1a1a; }
  .ticket-end { flex: 0 0 60px; background: #ffffff; -webkit-mask-image: url("#bite"); mask-image: url("#bite"); }
</style>
<svg width="0" height="0" aria-hidden="true" style="position: absolute">
  <mask id="bite" maskContentUnits="objectBoundingBox">
    <rect width="1" height="1" fill="white"></rect>
    <path d="M1.1 0.2 Q0.3 0.5 1.1 0.8 Z" fill="black"></path>
  </mask>
</svg>
<div class="ticket"><p class="ticket-body">Row 4, seat 12</p><div class="ticket-end"></div></div>
```

Fallback: without masks, images and cards are normal rectangles and the text is complete. Feature test: `@supports (mask-image: none) or (-webkit-mask-image: none)`.

Support: Masks Widely available, Baseline since 2023-12-07, as of 2026-11.

See also: visual-design/complex-shapes, visual-design/visually-texture-content

## visual-design/teaser

Use when: the end of an excerpt must fade, or fade and blur, before a paywall or link.

Rules:

1. Use a mask, not a colour overlay. It works on any background and does not block interaction.
2. Truncate the content at the source. Use scroll hints for a scroller, and `line-clamp` for a short plain text.
3. Size the fade in lines (for example 3lh); a percentage grows with the text.
4. Put no links or controls in the faded part, and the call to action after it. Masked content stays in the DOM, accessibility tree, find and copy.
5. If CSS cuts the text, use `max-block-size` and `overflow: clip`, so it is not a scroller. In vertical writing, change the gradient direction.
6. For blur, use a pseudo-element on the parent; a backdrop filter in the masked element does not blur its text.
7. Extend it past the text at the sides and the end by at least the radius, better 2 times, and ramp it with a mask, so no hard edge shows.
8. Make the fade longer than the blur (9lh and 5lh) and keep the radius small (0.1em), or a ghost of sharp text shows.
9. For a growing radius, stack 4 to 6 layers (1, 2, 4, 8px) with overlapping masks; each costs a layer. Use no SVG filter in `backdrop-filter`.

Example:

```html
<style>
  .excerpt { position: relative; line-height: 1.5; }
  .excerpt > div { max-block-size: 18lh; overflow: clip; mask-image: linear-gradient(to bottom, black calc(100% - 9lh), transparent); }
  .excerpt::after { content: ""; position: absolute; inset: auto -0.2em -0.2em; block-size: 5lh; backdrop-filter: blur(0.1em); mask-image: linear-gradient(to bottom, transparent, black); pointer-events: none; }
</style>
<div class="excerpt"><div><p>The tide left early that morning, and the harbour was quiet.</p></div></div>
<a href="/subscribe">Read the full story</a>
```

Fallback: none needed. Without `backdrop-filter`, only the fade shows. Feature test: `@supports (backdrop-filter: blur(1px))`. Safari and Firefox do not apply SVG references there. Add the prefixed mask only if your targets need it.

Support (as of 2026-11): Masks Widely, 2023-12-07. `lh` Widely, 2023-11-21. `backdrop-filter` Newly, 2024-09-16.

See also: ui-atoms/scroll-hints, ui-atoms/single-line-overflow, visual-design/complex-shapes

## visual-design/typography

Use when: you set text styles for reading.

Rules:

1. Use a unitless line height, for example 1.5, and no px font sizes, so text scales.
2. Set no fixed height on text boxes. Text must survive line height 1.5, paragraph space 2em, letter space 0.12em and word space 0.16em (WCAG 1.4.12).
3. Keep lines at 80 characters or less, about 60ch, because the digit 0 is wider than most letters.
4. Avoid justified text. If used, add automatic hyphens and `lang`. Use `text-align: start`.
5. Avoid ornate body fonts, capitals for emphasis and frequent emphasis; they slow reading.
6. Let text grow to 200% and reflow at 320 CSS px (WCAG 1.4.10). Avoid `nowrap` and fixed widths on running text.
7. Apply wrap rules from visual-design/improve-text-layout-and-legibility, not on all elements.
8. Use `clamp()` with font and viewport parts for fluid size, maximum at or below 2.5 times the minimum (WCAG 1.4.4). Never `vw` alone, because zoom has no effect.

Example:

```css
body { line-height: 1.5; text-align: start; overflow-wrap: break-word; }
article { max-inline-size: 60ch; }
h1 { font-size: clamp(2rem, 1.25rem + 3vw, 4rem); line-height: 1.15; }
.callout { min-block-size: 4rem; padding: 1em; }
```

Fallback: none needed for these properties; for newer wrap values, use the feature test `@supports (text-wrap: pretty)`.

Support: no Baseline data for this topic as a whole, as of 2026-11. Check each feature.

See also: visual-design/improve-text-layout-and-legibility, css/responsive-design, accessibility/respect-os-text-scale

## visual-design/visual-effects

Use when: a surface needs depth, gradients or patterns.

Rules:

1. Layer shadows for soft depth. Use `drop-shadow()` for non-rectangular shapes, and `isolation: isolate` to limit blending.
2. State the interpolation space. Use `oklab` by default and for neutrals and fades; `oklch` only between 2 saturated hues, because it can leave the gamut. Use `srgb` only with a reason.
3. Make patterns from hard colour stops; they need no images. A second stop position of 0 is corrected automatically.
4. Build patterns as follows: stripes, 2 hard stops with a background size of 2 periods; diagonal, a repeating gradient at -45deg; checks, a repeating conic gradient in quarters on a 2em tile; dots, 2 radial layers offset by the distance on a tile of 2 distances, with a 1px soft edge; pie, a conic gradient on a circle.
5. Give a gradient chart text, a label, a table or a description list too.
6. Check text over a gradient against every stop: 4.5:1, or 3:1 for large text (24px, or 18.66px bold) and icons.

Example:

```css
:root { --in-oklab: ; --in-oklch: ; }
@supports (background: linear-gradient(in oklab, white, black)) {
  :root { --in-oklab: in oklab; --in-oklch: in oklch; }
}
.banner {
  background: linear-gradient(to right var(--in-oklab), #0b3d75, #063a3a);
  color: #ffffff;
  box-shadow: 0 1px 2px rgb(0 0 0 / 0.2), 0 6px 16px rgb(0 0 0 / 0.15);
}
.checks { background: repeating-conic-gradient(#e3e7ec 0 25%, #ffffff 0 50%) 0 0 / 2em 2em; }
```

Fallback: hold the interpolation words in an empty property and fill it in the support block above. The gradient needs other words, such as a direction, in its preamble, or it is invalid. `color-mix()` does not need this.

Support: no Baseline data for this topic as a whole, as of 2026-11. Check each feature.

See also: visual-design/color, visual-design/complex-shapes, accessibility/accessibility

## visual-design/visually-stable-font-fallbacks

Use when: text must not shift or change legibility when a web font replaces a fallback font.

Rules:

1. Set `font-size-adjust` on the text or a container, with the font stack.
2. Give a number, which is x-height divided by font size, for example 0.545 for Verdana. `from-font` reads the ratio from the first available font, and that is the fallback while the web font loads, so a number is safer against shift.
3. Use `cap-height` for capital headings and `ch-width` for monospace, because x-height does not describe them.
4. Test with the web font blocked.

Example:

```css
body {
  font-family: "Site Sans", Verdana, sans-serif;
  font-size: 1rem;
  font-size-adjust: 0.545;
}
```

Use the ratio of your own web font.

Fallback: `@font-face` descriptors `size-adjust`, `ascent-override` and `descent-override` on the fallback font, which need more calculation. Else the default size and possible shift (CLS). Feature test: `@supports (font-size-adjust: 0.5)`.

Support: Newly available, Baseline since 2024-07-25, as of 2026-11. Chrome and Edge 127, Firefox 118, Safari 17.

See also: visual-design/visually-stable-mixed-fonts, visual-design/typography, performance/overview

## visual-design/visually-stable-mixed-fonts

Use when: 2 font families in the same text or theme look different in size.

Rules:

1. Use `font-size-adjust: from-font` on the container. Nested elements with other families use its ratio.
2. When the reference font is not an ancestor, as in a theme switch, set a number such as 0.51 for the alternate theme, because there is nothing to inherit.

Example:

```css
.prose { font-family: Georgia, serif; font-size-adjust: from-font; }
.prose code { font-family: "Courier New", monospace; }
.theme-alt .prose { font-family: Verdana, sans-serif; font-size-adjust: 0.51; }
@supports not (font-size-adjust: from-font) {
  .prose code { font-size: 1.1em; line-height: 1.6; }
}
```

Fallback: set font size and line height by hand in `@supports not (font-size-adjust: from-font)`, as above. Choose fonts of similar x-height.

Support: Newly available, Baseline since 2024-07-25, as of 2026-11. Chrome and Edge 127, Firefox 118, Safari 17.

See also: visual-design/visually-stable-font-fallbacks, visual-design/typography

## visual-design/visually-texture-content

Use when: content itself must look worn, grainy or patterned.

Rules:

1. Use a repeating image mask with a fixed size, for example 300px, for realistic texture. Parts of the content become transparent.
2. Use gradient layers for patterns, for example 4 gradients at 45deg on a 20px tile for checks.
3. Expect `mask-mode: match-source`: an inline SVG mask uses luminance, an image or gradient uses alpha. Override it if necessary.
4. Put prefixed properties before the standard ones only if your targets need them.
5. Keep text readable with and without the texture.

Example:

```css
.worn {
  --scratches: linear-gradient(45deg, black 85%, transparent 85%);
  -webkit-mask-image: var(--scratches);
  -webkit-mask-size: 20px 20px;
  -webkit-mask-repeat: repeat;
  mask-image: var(--scratches);
  mask-size: 20px 20px;
  mask-repeat: repeat;
}
```

Fallback: without masks the content is solid. A background image can imitate the texture in the feature test `@supports not ((mask-image: none) or (-webkit-mask-image: none))`.

Support: Masks Widely available, Baseline since 2023-12-07, as of 2026-11. Chrome and Edge 120, Firefox 53, Safari 15.4.

See also: visual-design/complex-shapes, visual-design/shaped-cutouts, visual-design/visual-effects
