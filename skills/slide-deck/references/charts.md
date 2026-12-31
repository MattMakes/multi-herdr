# Charts

The template script draws charts as inline SVG. No chart library and no
network access are needed. Charts use the brand primary color, a faint grid
and light axis labels. A single series gets no legend. A doughnut lists its
slices next to the ring, because each slice is a separate category.

## Markup

Put a `figure` with the `chart` class in a slide. The script fills it.

```html
<section class="slide">
  <h2>Sign-ups nearly doubled every week</h2>
  <figure class="chart a-fade-up"
          data-type="line"
          data-labels="Week 1,Week 2,Week 3,Week 4"
          data-values="40,95,160,310"></figure>
</section>
```

| Attribute | Value |
|---|---|
| `data-type` | `line` (default), `bar`, `doughnut` or `radar` |
| `data-labels` | comma-separated labels, 1 per value |
| `data-values` | comma-separated numbers |

Pick the type by the data:

- `line`: a trend over time (monthly revenue, weekly sign-ups).
- `bar`: compare amounts across a few categories or periods.
- `doughnut`: shares of one whole (revenue by channel), 2 to 6 slices.
- `radar`: 1 item scored on 4 to 8 dimensions.

The chart sizes itself to the free space of the slide. Keep 1 chart per
slide, with a headline that states the takeaway. A chart holds 1 series (1
`data-values` list). To compare 2 series, use 2 slides, a comparison table
or 2 big numbers.

## No numbers available

Ask the user for the figures. If the user wants the deck now, or no answer
comes, draw the chart
with placeholder values and write `Placeholder data` in the slide headline or
a caption, so nobody mistakes it for real results.

## Trend line inside text

For a tiny inline trend next to a metric, write a small SVG by hand:

```html
<svg class="spark" viewBox="0 0 100 30"><polyline points="0,26 33,20 66,12 100,3"
  style="fill:none;stroke:var(--color-primary);stroke-width:3"/></svg>
```

Scale the points so the lowest value is near y=28 and the highest near y=2.
