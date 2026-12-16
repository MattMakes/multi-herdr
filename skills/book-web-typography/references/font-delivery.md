# Delivering web fonts

## Formats

- Serve WOFF2 first. Add WOFF as a second source only if very old browsers
  matter.
- Avoid on the web: uncompressed `.ttf` and `.otf` downloads, EOT, and SVG
  fonts.

## Byte budget

- All font files together: under about 200 KB. This is a budget, not a
  measured limit (unsourced).
- Ship only the weights and styles the design uses.
- One variable font can replace several static files.
- Subset each file to the character ranges you need, and use
  `unicode-range` to split files per language or script. Many font tools
  can subset. Pick the one your build already uses, and keep every glyph
  your readers need (see `responsible-use.md`).

## Preload

Preload at most 2 or 3 files, and only those visible on first paint (for
example the body regular and the main heading weight). A preload needs
`as="font"`, the font MIME type and `crossorigin`, even for same-origin
files.

```html
<link crossorigin rel="preload" type="font/woff2" as="font" href="/fonts/body-var.woff2">
```

## Display behavior

`font-display` decides what appears on screen during a font download.

| Value | Use |
|---|---|
| `swap` | Body copy. Fallback text appears at once and swaps when the font arrives. |
| `block` | Display text where a visible swap would jar. Keep the block short. |
| `fallback` | A speed compromise: short block, short swap window, then the fallback stays. |
| `optional` | The strongest speed compromise: the font is used only if it is ready almost at once. |
| `auto` | Avoid. It leaves the choice to the browser, which often hides text. |

## Fallback stacks

- End every stack with local fonts, then a generic keyword (`serif`,
  `sans-serif`, `monospace`, `system-ui`).
- Prefer installed fallbacks whose metrics are close to the custom face.
- Adjust a `local()` fallback face with these descriptors:
  - `size-adjust`
  - `line-gap-override`
  - `ascent-override`
  - `descent-override`

  The fallback then takes the same space as the custom face, and the page
  does not shift on swap.
- `system-ui` alone is a zero-download option.

```css
@font-face {
  font-family: "Body Text";
  src: url("/fonts/body-var.woff2") format("woff2");
  font-weight: 300 800;
  font-display: swap; font-style: normal;
}

@font-face {
  font-family: "Body Fallback"; font-style: normal;
  src: local("Georgia");
  size-adjust: 104%;
  ascent-override: 92%;
  descent-override: 24%;
  line-gap-override: 0%;
}

body {
  font-family: "Body Text", "Body Fallback", Georgia, serif;
}
```

Measure the override values against the real custom face. The numbers above
show the shape of the rule, not values for any font.

## Worked case: blank text for 2 seconds

On a slow connection, a shop's item page stays empty of text for 2 seconds
before the type appears. Plan:

1. Set `font-display: swap` on the body faces, so text shows at once.
2. Preload the 2 or 3 files visible on first paint.
3. Convert every file to WOFF2.
4. Subset to the characters the page uses.
5. Add a metric-matched local fallback with the override descriptors, so
   the swap does not move the layout.
