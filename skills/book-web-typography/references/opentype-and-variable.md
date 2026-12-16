# OpenType features and variable fonts

## OpenType features

| Feature | Where |
|---|---|
| Standard ligatures | On for prose. In code, turn off only the optional ones that merge characters; never disable shaping a script needs. |
| Old-style figures | Running text, where numbers sit among lowercase letters. |
| Tabular lining figures | Tables, prices, quantities: digits of equal width line up in columns. |
| Small caps | Acronyms, with the real small-cap glyphs of the font. |
| Fractions | Recipes, measurements, where a real fraction glyph helps. |

Prefer `font-variant-*` properties where one exists. Use
`font-feature-settings` only for a feature with no high-level property.
A `@supports` query shows only that the browser reads a property, not that
the font has the glyphs. Check the font's feature list (`smcp` and `c2sc` for
all small caps). Where real small caps are required, disable synthesis, or
the browser may fake them.

```css
p {
  font-variant-ligatures: common-ligatures;
  font-variant-numeric: oldstyle-nums;
}

code, pre {
  font-variant-ligatures: no-common-ligatures no-contextual;
}

table {
  font-variant-numeric: lining-nums tabular-nums;
}

abbr {
  font-variant-caps: all-small-caps;
  font-synthesis-small-caps: none;
}

.amount {
  font-variant-numeric: diagonal-fractions;
}
```

## Variable fonts

Benefits to point out:

- One file, usually smaller than several static weights together.
- Any weight in between, such as 450 or 650.
- Gradual transitions in weight or width, for example on hover or across sizes.

Configure:

1. In `@font-face`, declare the ranges the file supports, for example
   `font-weight: 100 900` and `font-stretch: 75% 125%`.
2. Use the standard properties `font-weight`, `font-stretch` and
   `font-style`. Use `font-variation-settings` only for custom axes that
   have no standard property.

```css
@font-face {
  font-family: "Brand Sans";
  src: url("/fonts/brand-sans-var.woff2") format("woff2");
  font-weight: 100 900;
  font-stretch: 75% 125%;
  font-display: swap;
}

h1 {
  font-family: "Brand Sans", system-ui, sans-serif;
  font-weight: 720;
  font-stretch: 90%;
}
```
