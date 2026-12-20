# Fluid and responsive type

## Rule: always bound the size

Use `clamp(min, preferred, max)`. The middle term mixes a `rem` part and a
`vw` part. The `min` and `max` stop the text from shrinking or growing
without limit.

A bare viewport unit such as `font-size: 3vw` is unsafe. It becomes
unreadable on narrow phones, huge on wide screens, and it can ignore the
user's zoom and default size settings. Keep a `rem` part in every fluid
size for that reason.

## Deriving the middle term from 2 points

Choose 2 points: the minimum text size for a narrow screen width, and the
maximum text size for a wide screen width. Then:

1. slope = (large size - small size) / (large viewport - small viewport)
2. `vw` part = slope x 100
3. intercept = small size - slope x small viewport
4. `rem` part = intercept / 16, which assumes the 16px reference size
5. Write `clamp(small rem, vw part + rem part, large rem)`, with each size
   divided by 16.

### Worked case: 16px at 360px, 20px at 1280px

1. slope = (20 - 16) / (1280 - 360) = 4 / 920 = 0.004348
2. `vw` part = 0.4348vw
3. intercept = 16 - 0.004348 x 360 = 14.435px
4. `rem` part = 14.435 / 16 = 0.9022rem
5. Result:

```css
html {
  font-size: clamp(1rem, 0.4348vw + 0.9022rem, 1.25rem);
}
```

Check: at 360px the middle term is 14.435 + 1.565 = 16px. At 1280px it is
14.435 + 5.565 = 20px. Outside that range, the 1rem floor and 1.25rem
ceiling hold.

## Check text resizing

Zoom narrows the viewport, so the `vw` part shrinks while you zoom. From a
1280px window, the case above renders at about 34.4px at 200% page zoom, not
40px. Test each fluid size in a browser: it must reach twice its 100% size
with the zoom controls at every width you support. When it cannot, set `rem`
sizes and change them at breakpoints.

The `clamp` method also works for fluid padding and margins.

## Breakpoints and order

- Breakpoints are fine too. Raise body size and leading a little on wider
  screens.
- Write the phone styles first, then add `min-width` queries for larger
  screens.
- Use a container query for a widget that responds to the width of its
  parent box, not to the window.

```css
body {
  font-size: 1.0625rem;
  line-height: 1.55;
}

@media (min-width: 60em) {
  body {
    font-size: 1.125rem;
    line-height: 1.65;
  }
}

.card {
  container-type: inline-size;
}

@container (min-width: 30em) {
  .card h3 {
    font-size: 1.5rem;
  }
}
```
