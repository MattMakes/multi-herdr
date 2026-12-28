# Worker columns are equalised to absolute targets, 1 resize at a time

`horch balance`, and the balance step of `horch tile`, make every worker
column of a tab the same width. This is not decoration. `horch layout`
decides whether a grid is ragged from the exact integer edges of the
half-height panes, and never reads the split tree. Identical column
boundaries in both rows are the precondition of that analysis. Fresh herdr
splits give a halving cascade: 3 columns come out 1/2, 1/4, 1/4. Once a
divider drifts, the rows stop agreeing on integers, the analysis invents
phantom columns and reports `ragged` for a grid whose rows both hold N
panes. Acting on that advice adds a third pane to a column and drives the
grid to `offgrid`, where the advisor has no suggestion at all.

The target is absolute: boundary `k` of an `n`-column row belongs at
`x0 + round(k * w / n)`, derived only from the extent of the row and its
column count (`crates/horch-core/src/workspace/balance.rs`, `tile.rs`).
Concurrent passes aim at the same schedule, so a nudge of 1 pass is never
undone by another, at worst repeated. So balancing needs no lock.

Every loop that moves a divider sends 1 `herdr pane resize` and re-plans
against the layout that herdr hands back, instead of predicting the next
position. Real geometry needs no prediction, so accumulated rounding cannot
walk the grid off target.

## Consequences

- A herdr row is a right-leaning binary chain, not a flat N-way container.
  Divider `k` belongs to a split that spans `[pos[k-1], x1]`, moving it
  rescales everything to its right in proportion, and `--amount` is a
  fraction of that span. A divider is moved by asking the pane on the side
  it should grow into to grow.
- The targets come from the grid, not from pane edges, so a row with a
  spanning bottom pane still lines up with the row above it.
- The reply says whether the resize changed anything. It did not when the
  divider is against the minimum pane width. That is the loop breaker of
  every resize sequence, so horch discovers the minimum width instead of
  stating one. A loop also stops when a divider is asked to move from the
  same place twice, which means the previous resize did not land.
- `horch balance` refuses to equalise unless the 2 rows hold the same number
  of panes over the same extent. Unequal rows mean a column is half built or
  half drained. Equalising 1 row alone would move it off the other row's
  integers and make the phantom raggedness that this decision prevents.
- Panes are grouped into rows by `y`, never by `x`, so the grouping stays
  correct exactly when the columns have drifted.
- Geometry checks accept a difference of 1 cell. This absorbs herdr border
  rows and herdr's rounding of split ratios to 4 decimal places, which moves
  pane rectangles by up to 1 cell. horch formats `--ratio` and `--amount`
  with 4 decimal places, so a request stays in step with what herdr can
  honour.
- The layout analysis counts the panes stacked over a column slice instead
  of comparing heights, so a column split with an uneven ratio still reads
  as 2 rows.
- The smoke check proves that the process of a pane survived a move by a
  count that it writes to a file, not by screen text. A pane squeezed to a
  few columns shows nothing readable.
- `horch balance` without `--pane` evens every worker tab. The orchestrator
  is alone in its tab, so that tab has no column to even.
