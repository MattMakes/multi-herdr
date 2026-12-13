# Synonyms expand the query only, at a discount

Search folds word endings and expands synonyms. Both rules live in
`crates/horch-core/src/skill_graph/search/`, and their data is 1 file,
`crates/horch-core/src/skill_graph/synonyms.yaml`, compiled into the binary.

**Word folding.** The endings "-s", "-es", "-ies", "-ing" and "-ed" fold to 1
form at index time and at query time. An ending folds only when the result is
a word that the corpus itself holds, so "rendering" becomes "render" and
"string" stays. The `fold_exceptions` list names pairs that pass that test
and are still wrong, such as "missing" and "miss". A skill id is matched
whole before folding.

A stem also has a minimum length: 2 letters for "-s" and "-ies", 3 letters for
"-es", "-ing" and "-ed". The corpus holds single letters, so without the
minimum "red" became "r" and a title about a red gate matched each text with
the word "r". A minimum is a rule for each such word. The exception list would
need a line for each one.

**Synonym groups.** A group is 2 or more terms that mean the same thing, such
as `sfx` and `sound effect`. A term is 1 word or a phrase, and it belongs to
at most 1 group. Synonyms expand the query only. The index holds each
document's own words, so the author's word is never replaced.

## Parameters

- **`SYNONYM_DISCOUNT` = 0.5.** A document matched only through a synonym gets
  half of the word's score. The author's own word is stronger evidence, so an
  exact match ranks above a synonym match.
- **The larger score counts, not the sum.** A document that holds both the
  query word and its synonym is not counted twice for 1 idea.

## Consequences

- **A synonym is added by editing 1 YAML file.** No code changes.
- **`horch skills graph check` validates the file:** the schema version, no
  unknown keys, at least 2 terms in a group, no term in 2 groups, and every
  term survives the tokenizer. A term that no skill and no teammate holds is a
  finding, not a failure.
- **The reason names the synonym** as "\<query word> as \<synonym>", so a
  surprising hit is explained.
- **Synonyms come from the bundled file only.** A user file is a later
  decision.
