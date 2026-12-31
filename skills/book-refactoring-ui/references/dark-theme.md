# Dark theme

The colors of a dark theme (surfaces, ink, accent, elevation) are in
`ui-taste`, `references/color.md`. This sheet covers how to switch themes and
what to check.

## Switching themes

Goal: the right theme is applied before the first paint, so the page does
not flash the wrong one. An explicit user choice beats the system setting,
and the choice survives a reload.

Token layers:

1. Base tokens (spacing, radius, type sizes): the same in every theme.
2. Semantic color tokens, for example `--bg`, `--bg-subtle`, `--text`,
   `--text-muted`, `--border`, `--primary`. Use the project's names when it
   has them. Each theme sets its own values.
3. Component tokens: point at semantic tokens, never at raw colors.

Selecting the theme:

- Drive it from `prefers-color-scheme`, an attribute on `<html>`, or a class.
- Store an explicit user choice in `localStorage`.
- On load, a stored choice wins. Without one, follow `prefers-color-scheme`.
- Place the switch in the top bar or on the settings page. Offer 2 choices
  (light, dark) or 3 (light, dark, follow system).

The snippet is one way to do it in a static page: it uses a `data-theme`
attribute. Place it so that it runs before the first paint. Use the
project's own mechanism (a cookie, a framework theme provider) when it has
one.

```html
<script>
  const stored = window.localStorage.getItem("theme");
  const { matches: osDark } = window.matchMedia("screen and (prefers-color-scheme: dark)");
  document.documentElement.dataset.theme = stored ?? (osDark ? "dark" : "light");
</script>
```

## Dark theme review

Check that the dark theme has:

- Readable text at the required contrast.
- Clear hierarchy.
- A visible focus ring.
- Error and success states that stay distinct.
- Visible icons and input borders.
- Elevation that still reads.
- A brand color that is still recognizable.
- Photos dimmed a little, and a dark syntax theme for code blocks.
