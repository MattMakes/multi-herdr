# The copied-text gate combines 4 measures

The copied-text gate compares each file of a unit with the outside source
and the handed-off specs. It uses 4 measures: n-gram overlap in all indexed
languages, token similarity with identifiers replaced by placeholders, runs
of consecutive identical lines, and runs of copied data values. Raw n-grams
alone miss a copy with new names, a copied block of lines and a copied data
table.

## Consequences

- Each measure has a default limit, and the operator can configure the
  limits.
- The similarity measure has a minimum token floor, so that small
  boilerplate files do not fail.
- A fix list names only the clean file, the line range and the check kind. It
  never holds source text, source paths or matched text.
