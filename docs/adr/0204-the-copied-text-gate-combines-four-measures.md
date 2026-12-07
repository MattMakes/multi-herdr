# The copied-text gate combines 4 measures

The copied-text gate compares each file of a unit with the outside source
and the handed-off specs. It uses 4 measures: n-gram overlap in all indexed
languages, token similarity with identifiers replaced by placeholders, runs
of consecutive identical lines, and runs of copied data values. Raw n-grams
alone miss a copy with new names, a copied block of lines and a copied data
table.

## Consequences

- The default limits are 30% token similarity for code and 20% for prose,
  and 5 identical non-trivial lines in sequence. The n-gram windows are 6
  words for prose ([0191](0191-the-overlap-check-reads-prose-with-a-6-word-window.md)),
  and 8 words and 12 tokens for code. The operator can configure the limits.
- The similarity measure has a minimum token floor, so that small
  boilerplate files do not fail.
- A fix list names only the clean file, the line range and the check kind. It
  never holds source text, source paths or matched text.
