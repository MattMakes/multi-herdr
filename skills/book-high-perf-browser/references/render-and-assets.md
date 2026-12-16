# Render path and asset loading

## How the browser gets to pixels

1. Parse HTML into the DOM.
2. Parse CSS into the CSSOM.
3. Combine DOM and CSSOM into the render tree.
4. Layout: compute size and position.
5. Paint: fill in pixels.
6. Composite: put layers together on screen.

What blocks:

- CSS blocks rendering. Nothing paints until the CSS the page needs has loaded.
- A plain `<script>` blocks the HTML parser, and it also waits for CSS loaded above it.

## Fixes for late first paint

- Inline the CSS for above-the-fold content in the `<head>`.
- Load the full stylesheet so that it does not block: link it with `media="print"`, and switch its `media` to `all` from an external script. Under a Content Security Policy, `script-src` must allow that script by its source, nonce or hash. When it cannot, or when the trace shows the stylesheet costs little, keep a regular stylesheet link instead.
- Add `defer` to scripts by default. `defer` keeps execution order and runs after parsing.
- Use `async` only for scripts that depend on nothing and that nothing depends on, such as some analytics.
- Give stylesheets that apply only sometimes a `media` attribute, such as `print` or a width query. Then they do not block the first render.
- Remove CSS that no page uses.

```html
<head>
  <style>header { display: flex; } .hero { min-height: 60vh; }</style>
  <link id="main-css" href="/assets/main.d41c07.css" media="print" rel="stylesheet">
  <noscript><link href="/assets/main.d41c07.css" type="text/css" rel="stylesheet"></noscript>
  <link media="print" href="/assets/print.b44a10.css" type="text/css" rel="stylesheet">
  <script src="/assets/apply-css.5c2e81.js" defer></script>
  <script src="/assets/app.91d2f3.js" defer></script>
</head>
```

```js
const sheet = document.getElementById("main-css");
if (sheet.sheet) sheet.media = "all";
else sheet.addEventListener("load", () => { sheet.media = "all"; });
```

Under a strict Content Security Policy, the inline `<style>` block also needs a hash or a nonce in `style-src`.

## Fonts

- Preload the 1 or 2 font files that the first view uses. Font preloads need `crossorigin`.
- Set `font-display: swap` (text shows at once in a fallback font) or `optional` (the font is used only if it arrives very fast). Without it, Chrome and Firefox hide text for up to 3 s.
- To reduce the layout shift of the swap, match the fallback font's metrics with `size-adjust` and the ascent and descent overrides.

```html
<link href="/fonts/text-regular.e91c.woff2" crossorigin rel="preload" type="font/woff2" as="font">
```

```css
@font-face {
  font-family: "Body";
  font-display: swap;
  src: url("/fonts/text-regular.e91c.woff2") format("woff2");
}
```

## Images

- Hero image (often the LCP element): mark it `fetchpriority="high"`, or `preload` it when CSS or JS discovers it late. Never lazy-load it.
- Use `loading="lazy"` only for images that start out of view.
- Use `srcset` and `sizes` so that each device downloads a suitable width.
- Offer AVIF or WebP through `<picture>`, with JPEG or PNG as the fallback.
- Give each image its `width` and `height` attributes, so that the browser reserves the space before the image arrives.

```html
<picture>
  <source type="image/avif" srcset="/img/hero-800.avif 800w, /img/hero-1600.avif 1600w" sizes="100vw">
  <source type="image/webp" srcset="/img/hero-800.webp 800w, /img/hero-1600.webp 1600w" sizes="100vw">
  <img src="/img/hero-1600.jpg" width="1600" height="900" alt="Product on a desk"
       fetchpriority="high">
</picture>

<img src="/img/review-1.jpg" width="400" height="300" alt="Customer photo" loading="lazy">
```

## Script weight

- Split code by route, and load features that the first view does not need on demand with dynamic `import()`.
- Remove unused dependencies. Check the bundle analyzer output for large libraries with small use.
- Ship modern syntax to modern browsers, and do not polyfill what they already support.
