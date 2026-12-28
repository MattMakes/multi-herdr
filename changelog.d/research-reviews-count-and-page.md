- The research skills support scoping and systematic reviews. `literature-survey`
  has a protocol, a screening log, a table of counts that must add up, and an
  extraction table. It no longer sends a health query to a service that the plan
  does not permit.
- `scholarly-search` can get the next page of an OpenAlex search with `page=`, up to
  10,000 works, and can search only titles and abstracts with
  `search_in=title_abstract`. Each OpenAlex request shows the daily budget that is
  left, also without a key.
- `evidence-investigation` gives each finding a status label and a defined
  confidence, and stops by independent origins and not at 5 sources.
  `research-critique` also covers limits, ethics and funding, compares several
  works, and writes the review that `wf-research` expects.
