- An OpenAlex work in `scholarly-search` has its language, volume, issue, pages,
  field-weighted citation score, number of references, kind of open access, PDF
  address, main topic, keywords, venue identifier and ISSN, and the position of
  each author. Author and venue profiles have the i10 index and yearly counts.
- `openalex_citations:` in `scholarly-search` takes `sort=date`. Most cited
  first is the default.
- `scholarly-search` gives the address of the article XML of a preprint, and the
  platform and institution of a preprint that became an article.
- `model-hub-lookup` with `--use-token` reads `HUGGING_FACE_HUB_TOKEN`, then
  `HUGGINGFACE_HUB_TOKEN`, when `HF_TOKEN` is not set.
- A training recipe names the training objective, the optimizer and the
  learning-rate schedule in `evidence-investigation`, `training-recipe-finder`
  and `experiment-reproduction`.
- `document-preview` finds pandoc in `/opt/homebrew/bin` when `PATH` has none.
- The research plan names the document to deliver and the journal or conference.
  Health surveys label cohort studies, case-control studies and secondary
  summaries, and report the smallest change that matters to patients.
