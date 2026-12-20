# Metric definition sheet and dashboard layout

## Definition sheet

Fill in 1 sheet for each metric that goes on a shared dashboard:

| Field | What to write |
|---|---|
| Name | Short label used everywhere |
| Description | What it means, in plain words |
| Formula | Numerator / denominator, with filters |
| Core action | The user action that counts |
| Data source | System or table it comes from |
| Cohort rule | How users are grouped (signup week or month) |
| Segments | Cuts that are always tracked |
| Owner | 1 named person |
| Guard metric | The number that would expose gaming |
| Baseline | Current measured value and its date |
| Target | Number, date, hit response, miss response, guard limit and breach response |
| Review rhythm | How often it is read and by whom |

The owner looks after the definition and keeps it stable. The owner does not
answer for whether the value goes up or down. If the formula changes, every
past value must be recomputed with the new formula before it is compared.

## Dashboard layout

- Show the focus metric big, with its trend line and its target line.
- Next to it, show 4 to 6 small supporting numbers. The guard is always one
  of them.
- Move every other metric to drill-down reports.
- Each week, the owner writes a short plain-language note on what moved and
  why.
- Every experiment proposal says how it expects to move the focus metric.
