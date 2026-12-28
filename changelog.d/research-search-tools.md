- `scholarly-search` and `paper-reading` wait up to 60 seconds for arXiv, and
  `scholarly-search` waits up to 100 seconds for an article file of Europe PMC.
  After a 429, neither tool asks arXiv again before the pause that it names.
- `paper-reading` gets the text of a paper also when the metadata service of
  arXiv is slow or limited, and lists the absent fields in `metadata_absent`.
- `scholarly-search`, `paper-reading` and `model-hub-lookup` report an answer
  with a wrong body as an error. It was "not found", 0 records or a report.
- `scholarly-search` makes 6 tries at a rate limit of Semantic Scholar with a
  key, and spaces NCBI requests by 125 ms with a key.
- `model-hub-lookup` shows `redirected` only for a repository that was renamed
  or moved.
