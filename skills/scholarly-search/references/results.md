# Results

## Common fields

| Field | Meaning |
|---|---|
| `source`, `requested_source` | The index that answered, and the one you named |
| `query`, `mode` | Your text, and the kind of lookup that ran |
| `total`, `returned` | Matches at the index, and records in this result |
| `notes` | Facts you must pass on: another index, another order, a filter in place of a search |
| `provenance` | A documentation link and each request with its number of attempts. Contact addresses are left out. |
| `untrusted` | A notice, and the names of the fields that hold outside text |
| `records` | The records |

A failure prints `error` with `type`, `message` and, for a service, `kind` and `status`, plus the requests made so far.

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
| `venue` | `name`, `issn`, ... | The profile, a second time beside `records` |

A Crossref record can hold `notices_about_this_work` (someone corrected or retracted this paper), `notices_issued_by_this_work` (this record is itself such a notice), and `retracted: true`. The last one appears only for a retraction of the paper itself.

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

The pause between 2 starts is 3 s at arXiv, 0.5 s at NCBI, and 1.2 s at Crossref. HTTP 429 leads to 2 more tries at arXiv and to 1 at NCBI, Crossref, Semantic Scholar, OpenAlex and the Europe PMC article service. A request ends after 25 s, or 30 s for article files.
