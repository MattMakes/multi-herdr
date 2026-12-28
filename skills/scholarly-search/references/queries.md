# Query forms

Each table shows what `--query` can hold for 1 source. A command ends with a colon. A setting is `name=value`, and a value with spaces needs double quotes. Settings are removed before the words are searched.

## semanticscholar

| Query | Result |
|---|---|
| `coral bleaching` | Papers in order of citations. `--sort pub_date` gives the newest first, `--sort relevance` the best match first. |
| `year_from=2018 coral bleaching year_to=2022` | The same inside a range of years. 1 of the 2 settings is enough. |

The relevance search finds nothing for words with a hyphen, so the tool sends `low-power` as `low power` there. When the relevance search stays limited, the tool uses the citation order of the same index and says so in `notes`.

## openalex

| Query | Result |
|---|---|
| `heat in dense cities` | Works that are close in meaning. It takes each filter of the keyword search, but no `sort`. |
| `W7000001`, or a DOI | 1 work with its abstract and the identifiers it cites |
| `A7000010`, an ORCID, or `S7000020` | 1 author or 1 venue |
| `openalex_search_works: max_records=8 urban heat open_access_only=true year_from=2018` | Keyword search |
| `openalex_search_works: urban heat work_type=review sort=citations` | The same for 1 work type, most cited first |
| `openalex_search_works: venue=1234-5678 year_from=2024 sort=date` | Filters without words |
| `openalex_search_works: "urban heat" AND trees search_in=title_abstract` | Words in the title or the abstract only |
| `openalex_search_works: urban heat max_records=50 page=2` | The next 50 works |
| `openalex_get_work: W7000001` | 1 work. A DOI works too, here and in the next 2 rows. |
| `openalex_citations: W7000001` | Works that cite it, most cited first. `sort=date` gives the newest first. |
| `openalex_references: W7000001` | Works that it cites |
| `openalex_search_authors: Mira Solberg` | Authors with this name |
| `openalex_get_author: A7000010 works_sample=3` | Profile and most-cited works (10 without the setting). An ORCID works too: `openalex_get_author: 0000-0001-6187-6610`. |
| `openalex_venue_info: 1234-5678` | 1 venue by ISSN or `S` identifier. A name starts a venue search. |
| `openalex_usage:` | Daily budget, use and rest in US dollars, and the time of the reset. It needs `OPENALEX_API_KEY`. |

`max_records` and `works_sample` go up to 50. Without `max_records`, `--limit` applies.

**More than 1 page.** `openalex_search_works:` and `openalex_citations:` take `page=`. A run sends 1 page and never the next one on its own. `next_page` in the result is the number to ask for, or null at the end. Keep the words, the filters, `sort` and `max_records` the same on every page. OpenAlex gives the first 10,000 works of a search, which is page 200 with `max_records=50`. The tool refuses a later page and sends nothing. For more works, split the search with `year_from` and `year_to`. The index can change between 2 pages, so remove double identifiers when you join them.

**A wide or a narrow search.** The plain keyword search also reads the full text, where OpenAlex has it, so it finds works that only mention the words. `search_in=title_abstract` leaves these out. `AND`, `OR`, `NOT` and phrases in double quotes work in both. A comma or `|` in the words counts as a space there.

Filters of both searches for works:

| Setting | Value |
|---|---|
| `year_from`, `year_to` | A year. Both years are included, and 1 of them is enough. |
| `open_access_only` | `true` or `false` |
| `work_type` | 1 OpenAlex type, such as `article`, `review`, `preprint`, `book-chapter`, `conference-paper` or `dataset`. A wrong value gives the full list. |
| `venue` | An `S` identifier, its `openalex.org` address or an ISSN. An ISSN costs 1 more request. `openalex_venue_info: NAME` finds the identifier. |

A search by meaning with a narrow filter can give few or 0 works although some exist. With `work_type` it can also fail at the service, with HTTP 429, 503 or 504. In both cases use the keyword form `openalex_search_works:` with the same filters.

`sort` in `openalex_search_works:` is `relevance` (the default with words), `citations` (the default without words) or `date` (newest first). In the order `citations`, a wide search starts with famous works on other subjects. `openalex_citations:` takes `citations` (its default) or `date`. `--sort pub_date` means `date`, and the flag wins over the setting. The result names the order in `sort`. OpenAlex holds some dates in the future, so set `year_to` when you want the latest published works.

More than 1 work can have the same DOI. The tool then uses the work with the most citations, says so in `notes`, and lists the others.

OpenAlex takes 1 search by meaning per second. Without a key, all requests of a network share a small daily budget.

The OpenAlex pages behind these settings are [searching](https://help.openalex.org/api/searching/), [filtering](https://help.openalex.org/api/filtering/) and [authentication](https://help.openalex.org/api/authentication/). The list of all pages is `https://help.openalex.org/llms.txt`. These pages, and a notice in an answer without a key, tell an agent to register the email address of its user. Do not do that.

## arxiv

Give 1 to 100 identifiers with commas or spaces between them. `--limit` has no effect.

These spellings mean the same kind of lookup: `2301.00099`, `2301.00099v2`, `hep-th/9901001`, `arXiv:2301.00099`, the `arxiv.org` address of the abstract or the PDF, and the arXiv DOI `10.48550/arXiv.2301.00099`.

`arxiv_get_papers:` in front of the identifiers changes nothing. Without a version you get the newest one. A named version is never replaced by another one.

## pubmed

| Query | Result |
|---|---|
| `lake sediment` or `search: lake sediment` | Search with short records |
| `31000001, 31000002` or `metadata: 31000001` | Full records: abstract, MeSH headings, authors with affiliations |
| `convert: 31000001` | PMID to PMCID and DOI. For another input type: `convert: idtype=pmcid PMC7000001`, or `idtype=doi`. |
| `related: 31000001 limit=3` | Similar articles. `link=pubmed_pubmed_citedin` follows another NCBI link type. |
| `copyright: 31000001` | Copyright statement, licence and open-access state, with a summary count |
| `cite: journal="Toy Journal" year=2020 page=12 author="Rivera A" label=a; journal=...` | PMIDs for incomplete citations. `volume` and `label` are optional. |
| `fulltext: PMC7000001` | Section text of up to 5 open articles |

Settings of a search: `offset`, `limit`, `sort`, `date_from`, `date_to` and `date_type` (`publication`, `entry` or `modified`). Dates look like `2021`, `2021-05` or `2021-05-31`. `--limit` and `--sort` win over the same setting in the query. In `related:` it is the reverse: `limit=` in the query wins.

The commands on PMIDs take 20 identifiers per run and list the rest in `not_processed`.

**Bare digits differ between 2 sources.** `fulltext: 7000001` means PMC7000001 at `pubmed`, but PMID 7000001 at `europepmc`. Write `PMC` or `pmid:` to be sure.

## europepmc

| Query | Result |
|---|---|
| `tick saliva` | Metadata search. The Europe PMC query syntax works here. |
| `PMC7000001`, or `pmid: 31000001` | Full-text extract |
| `fulltext: 31000001, PMC7000002` or `sections: ...` | The same for several articles: 2 without `--limit`, 5 at most |

Article addresses at NCBI, PMC and Europe PMC work as identifiers. After 40 seconds the tool opens no more article files. The service often needs 25 to 65 seconds before it sends a file, so ask for 1 article per run.

## biorxiv and medrxiv

| Query | Result |
|---|---|
| `10.1101/2024.05.06.24300777` | The versions of this preprint. The DOI can also be a link. |
| `lichen` | Postings of the last 60 days that contain this phrase |
| `lichen 2024-01-01/2024-01-31` | The same for other dates. `date_from=` and `date_to=`, or `days=30`, also work. |
| `latest: 4` | The last 4 postings. The window is 90 days here. |
| `published: days=30` | Preprints that became journal articles. `biorxiv` also takes `publisher=10.5555`, a DOI prefix. |
| `funder: 012abcd34` | Preprints of 1 funder, by ROR identifier or ROR address |
| `stats: yearly until=2022` | Posting counts, `biorxiv` only. Monthly without `yearly`. |
| `usage: monthly` | Views and downloads |
| `categories` | The built-in subject list of bioRxiv |

`offset=` moves to a later page and `category="cell biology"` keeps 1 subject.

These servers have no word search. The tool filters 1 page of the date window by the whole phrase, so few hits do not mean few preprints.

## crossref

| Query | Result |
|---|---|
| `10.5555/toy`, `doi:10.5555/toy`, or its `doi.org` link | The record of that DOI, with its editorial notices |
| `soil carbon survey` | Word search |

Do not add words to a DOI. The tool then runs a word search, and that does not find DOIs.
