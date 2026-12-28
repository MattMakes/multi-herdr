# Results

## Common fields

| Field | Meaning |
|---|---|
| `source`, `requested_source` | The index that answered, and the one you named |
| `query`, `mode` | Your text, and the kind of lookup that ran |
| `total`, `returned` | Matches at the index, and records in this result |
| `notes` | Facts you must pass on: another index, another order, a filter in place of a search |
| `fallback` | Only after a failure with `--fallback`: `failed` lists each index with its `reason`, and `answered_by` is the index that supplied the records, or null |
| `provenance` | A documentation link and each request with its number of attempts. Keys and contact addresses are left out. An OpenAlex request also has `budget_left_usd` and `budget_resets_in_seconds`, with or without a key. |
| `untrusted` | A notice, and the names of the fields that hold outside text |
| `records` | The records. Each paper, author and venue starts with `stable_id`, such as `doi:10.5555/toy` or `arXiv:2301.00099v2`, and with `link`. |

An answer without the expected layout is a failure with the `kind` `answer`, never an empty result.

A failure prints `error` with `type`, `message` and, for a service, `kind`, `status` and `fallback_failed`, plus the requests made so far.

## Fields of some modes

| Mode | Field | Meaning |
|---|---|---|
| `arxiv-lookup` | `asked_for`, `found` | Counts. `found` includes duplicates when arXiv itself answered. |
| | `duplicates` | A second spelling, with the first one in `covered_by` |
| | `not_found`, `not_tried`, `not_processed` | No record; past the tenth paper at a second index; past 100 |
| `search` at `pubmed` | `query_translation` | How PubMed read your words |
| `search` | `has_more` | More results follow. At `europepmc` it can be true on the last page. |
| `recent-window-filter` | `window`, `scanned`, `in_window` | Dates, entries on the page that was read, and all postings in the window |
| `copyright` | `summary` | Counts by place of the answer |
| | `checked`, `answered_by` | In each record: the places that were asked, and the one that answered |
| `references` | `referenced_ids`, `no_record` | Every cited work, and those that OpenAlex did not return |
| `work-search`, `citations` | `sort` | The order: `relevance`, `citations` or `date` |
| | `next_page` | The value for `page=` in the next run. Null when there is no more, or when OpenAlex gives no more: `notes` then says so. |
| `work`, `citations`, `references` | `other_works_with_this_doi` | Only when more than 1 OpenAlex work has the DOI, 20 at most: identifier, title, year, citations and retraction state of each work that was not used |
| `usage` | `daily_remaining_usd`, `resets_at`, ... | What is left of the OpenAlex budget of your key |
| `venue` | `name`, `issn`, ... | The profile, a second time beside `records` |
| `published` | `platform`, `institution` | The preprint server, and the institution of the corresponding author |

A Crossref record can hold `notices_about_this_work` (someone corrected or retracted this paper), `notices_issued_by_this_work` (this record is itself such a notice), and `retracted: true`. The last one appears only for a retraction of the paper itself. An OpenAlex work always has `retracted`: true, false or null.

An OpenAlex work also has `openalex_id`, `pmid`, `pmcid`, `license` and `author_details`: the name, OpenAlex identifier, ORCID, `position` (`first`, `middle` or `last`), `corresponding` and institutions of each author. A list shows the first 8 authors, and the lookup of 1 work the first 100. `author_count` is the full number, or null when OpenAlex cut the list at 100. `license` belongs to the open copy behind `open_access_link`, and null means that OpenAlex knows none. The abstract is there with any licence, so check `license` before you copy it into something that others will read.

These fields of an OpenAlex work need care:

| Field | Meaning |
|---|---|
| `fwci` | Citations divided by those expected for the same type, year and field. 1.0 is the world average. Null for preprints, datasets and letters. |
| `pages` | `101-118`, an article number, or only the first page when OpenAlex has no last one |
| `reference_count` | The references that OpenAlex links to a work, which can be fewer than the paper lists |
| `corresponding` | True when a source marks the author. False can also mean that no source says so. |
| `open_access_status` | `diamond`, `gold`, `green`, `hybrid`, `bronze` or `closed` |
| `pdf_link` | The PDF of the open copy that `license` belongs to |
| `venue_id`, `venue_issn` | The values that `venue=` takes |
| `main_topic`, `keywords` | Assigned by a model of OpenAlex, not by the authors |

`counts_by_year` of an author or a venue starts with the newest year. `works_count` is what appeared in that year, and `cited_by_count` is the citations received in it.

A posting of bioRxiv or medRxiv has `xml_link`, the address of its article XML. The tool does not open it.

## Status of an article

| `status` | Meaning |
|---|---|
| `ok` | Text is in the record |
| `unrecognised` | Neither a PMID nor a PMCID. Nothing was sent. |
| `not-found` | Europe PMC does not know the article |
| `closed-access` | Metadata only |
| `no-pmcid` | No article file can exist |
| `file-unavailable` | The file did not load, or it was too large or unusable. See `reason`. |
| `skipped-time` | The 40 seconds of the run were over. Ask again for this article alone. |

## Length limits

Characters at most: section text 1200 (first 10 sections), abstract 2000 from an article file, 600 at Semantic Scholar and 6000 elsewhere, article title 500, section title 240, caption 600 and label 80 (first 8 figures and first 8 tables).

A text that was cut ends with `…`. At `europepmc`, `overview` lists all sections with their full length, and the counts cover all figures, tables and references. `europepmc` includes subsections in the section text. `pubmed` leaves them out.

## Waiting and retries

The pause between 2 starts is 3 s at arXiv, 0.5 s at NCBI (0.125 s with `NCBI_API_KEY`), 1 s at Semantic Scholar, and 1.2 s at Crossref. HTTP 429 leads to 2 more tries at arXiv and to 1 at NCBI, Crossref, Semantic Scholar, OpenAlex and the Europe PMC article service. With `SEMANTIC_SCHOLAR_API_KEY`, Semantic Scholar gets 5 more tries, with growing waits of 15 s at most.

When arXiv asks for a pause of more than 30 s, the tool does not try again, and the error names the pause.

A request ends after 25 s, after 60 s at arXiv, and after 100 s for the article service of Europe PMC. On 2026-12-28 that service took 26 s and 64 s to start 2 files.
