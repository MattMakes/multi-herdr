- `scholarly-search` filters OpenAlex searches by `work_type=` and `venue=`
  (OpenAlex identifier or ISSN), sorts them with `sort=relevance`, `citations`
  or `date`, and takes filters without search words.
- `scholarly-search` finds an OpenAlex author by ORCID, and an unknown
  identifier leads to the search by name.
- When several OpenAlex works have 1 DOI, `scholarly-search` uses the one with
  the most citations, says so, and lists the others.
- An OpenAlex work in `scholarly-search` has its PMID, PMCID and licence, and
  the ORCID and institutions of its authors.
