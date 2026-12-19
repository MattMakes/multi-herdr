# Data display

## Pick the form

| Data | Display |
|------|---------|
| 1 value | One big number |
| 2 values | Two numbers next to each other, plus the change as a percentage |
| A few exact values | A table |
| Comparing items | Bars. Lay them sideways when categories are numerous or their names are wordy |
| Change over time | Line or area chart |
| Parts of a whole | Pie with 5 slices or fewer, or a stacked bar |
| Distribution | Histogram or box plot |
| Correlation | Scatter plot |
| Composition over time | Stacked area or stacked bars, not a row of pies |

Example: visits come from phones (58%), laptops (31%) and tablets (11%).
Show 3 big percentages in a row, or a 3-slice pie with the
largest slice first and labels on the slices. A line chart is wrong here:
there is no time axis.

## Chart rules

Bars:

- The value axis starts at 0.
- Order bars by size, or by an inherent sequence such as months.
- Set the gap between bars from the project spacing scale, so each bar reads
  as separate and its label stays with it.
- Cap the count at 7 bars (ideally 5). Fold the rest into "Other".

Lines:

- 4 to 5 series at most.
- The axis may start above 0 only when all values sit in a narrow range.

Pies:

- 5 slices at most, largest first starting at 12 o'clock, each with its
  percentage.

All charts:

- Label values and series on the chart itself instead of a separate legend.
- Keep the palette to 7 clearly different hues or fewer. Never rely on red
  against green.
- Ordered data: 1 hue stepped in lightness.
- Data that diverges from a midpoint: 2 hues on either side of a neutral
  gray.
- Safe hue pairs: blue and orange, blue and yellow.
- No 3D, no second vertical axis, no mismatched scales, no ornament.
- Annotate anomalies, events and targets.

## Tables

- Right-align numbers. Left-align text.
- One precision and format per numeric column.
- Thin horizontal rules between rows. No vertical lines.
- Take cell padding from the project spacing scale, with no less at the sides
  than above and below.
- Optional: zebra rows, highlighting the row under the pointer, sorting
  controls that screen readers can name, a sticky header.

## Dashboards

1. Top row: headline metrics shown big, captioned in small type, with a
   colored arrow for the trend. Give the arrow a direction, not only a hue.
2. Middle: the main trend chart across the full width.
3. Bottom row: supporting charts beside a detail table.

Each chart has a text alternative for screen readers, and can offer a table
view of its data.
