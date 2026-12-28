# One entry point that sends a literature request to the chosen scholarly index

Spec `spec-literature-source-dispatch` for the skill `src-literature-databases`.

A caller names one of eight scholarly indexes and gives a request text. The entry point tidies the arguments, hands the request to that index, and returns one uniform result with records, counts and the addresses that were contacted. This spec covers the routing, the shared result shape, the optional switch to a second index, and the full behavior of three indexes: Crossref, Europe PMC metadata search and Semantic Scholar. The arXiv, OpenAlex, PubMed, preprint-server and Europe PMC full-text behaviors belong to sibling specs.

## Purpose

Find scholarly papers and their metadata in public indexes, with stable identifiers and a traceable origin for every record.

## Triggers

- The user wants papers on a topic.
- The user has a DOI and wants its metadata, or wants to know if the paper was retracted or corrected.
- The user has an arXiv, PubMed or OpenAlex identifier and wants the record behind it.
- A research claim needs a citable source.

## Outputs

- A structured result: the index that answered, the request text, the total match count, the count of records returned, the records, and the contacted addresses.
- The same result as readable text for the agent.
- A plain note whenever the records come from a different index or a different ordering than the caller asked for.

## Capabilities

- network: api.crossref.org, www.ebi.ac.uk, api.semanticscholar.org, api.openalex.org, export.arxiv.org
- reads: The environment setting CROSSREF_MAILTO

## Public contract

- constant `arXiv`: Public name of the preprint archive, for use in notes and messages.
- constant `arxiv`: Index name for arXiv identifier lookup.
- constant `biorxiv`: Index name for the bioRxiv preprint server.
- constant `crossref`: Index name for Crossref.
- constant `europepmc`: Index name for Europe PMC.
- constant `medrxiv`: Index name for the medRxiv preprint server.
- constant `openalex`: Index name for OpenAlex.
- constant `pubmed`: Index name for PubMed.
- constant `semanticscholar`: Index name for Semantic Scholar.
- constant `OpenAlex`: Public name of the open scholarly index, for use in notes and messages.
- constant `PubMed`: Public name of the biomedical index. Semantic Scholar also uses it as an identifier key.
- constant `bioRxiv`: Public name of the biology preprint server.
- constant `medRxiv`: Public name of the health sciences preprint server.
- constant `relevance`: Ordering value: best match first.
- constant `pub_date`: Ordering value: newest first.
- config-key `CROSSREF_MAILTO`: Optional environment setting with the contact address for Crossref only.
- endpoint `api.crossref.org`: Crossref host, reached over HTTPS. The works resource sits directly under the root.
- endpoint `/works`: Crossref resource for free-text search. A DOI added as one encoded segment gives a single record.
- config-key `mailto`: Crossref parameter for the contact address.
- config-key `query`: Search text parameter at all three services.
- config-key `rows`: Crossref parameter for the record limit.
- config-key `select`: Crossref parameter that takes a comma-separated list of the wanted fields.
- constant `DOI`: Crossref field: the identifier of a work or of a notice partner.
- constant `published-print`: Crossref field: print date.
- constant `published-online`: Crossref field: online date.
- constant `issued`: Crossref field: earliest known date.
- constant `date-parts`: Crossref field inside a date: nested lists of year, month and day.
- constant `container-title`: Crossref field: list of journal or book titles.
- constant `is-referenced-by-count`: Crossref field: citation count.
- constant `updated-by`: Crossref field: notices that target this work.
- constant `update-to`: Crossref field: notices that this work issues about others.
- constant `total-results`: Crossref field: total match count.
- endpoint `www.ebi.ac.uk`: Europe PMC host, reached over HTTPS.
- endpoint `/europepmc/webservices/rest`: Base path of the Europe PMC service on its host. The metadata search is the child resource named search.
- config-key `resultType`: Europe PMC parameter. The value lite selects the light record.
- config-key `pageSize`: Europe PMC parameter for the record limit.
- config-key `cursorMark`: Europe PMC paging parameter. An asterisk asks for the first page.
- config-key `format`: Europe PMC parameter. The value json selects JSON.
- constant `hitCount`: Europe PMC field: total match count.
- constant `nextCursorMark`: Europe PMC field: present when another page exists.
- endpoint `api.semanticscholar.org`: Semantic Scholar host, reached over HTTPS.
- endpoint `/graph/v1`: Base path on the Semantic Scholar host. The three resources that follow are relative to it.
- endpoint `paper/search`: Semantic Scholar ranked search.
- endpoint `paper/search/bulk`: Semantic Scholar bulk search with ordering.
- endpoint `paper/ARXIV:{id}`: Semantic Scholar lookup of one paper by arXiv identifier.
- config-key `fields`: Semantic Scholar parameter that takes a comma-separated list of the wanted fields.
- config-key `year`: Semantic Scholar parameter for a year range. It is also the name of the year field of a paper.
- config-key `limit`: Record limit parameter on the ranked route.
- config-key `sort`: Ordering parameter on the bulk route. Its value is a field name, a colon and a direction, with no spaces.
- constant `citationCount`: Semantic Scholar field: number of citations. As the ordering field with the falling direction it puts the most cited papers first.
- constant `publicationDate`: Semantic Scholar field: date of publication. As the ordering field with the falling direction it puts the newest papers first.
- constant `desc`: Falling direction in the bulk route ordering value.
- constant `externalIds`: Semantic Scholar field: identifiers in other systems, under the keys DOI, ArXiv and PubMed.
- constant `openAccessPdf`: Semantic Scholar field: holds the address of a free PDF.
- constant `paperId`: Semantic Scholar field: identifier of the paper.
- constant `www.semanticscholar.org`: Public website host of Semantic Scholar, reached over HTTPS. It serves the licence page.
- constant `/product/api/license`: Path of the licence page on the public website host. A Semantic Scholar result links this page.
- constant `year_from`: Setting inside the request text: first year of the range.
- constant `year_to`: Setting inside the request text: last year of the range.
- constant `Retry-After`: Standard response header with the wait time in seconds.

## Behaviors

- b1. Given A request that names one of the eight supported indexes, when The entry point receives it, then Only that index is contacted. Both preprint servers share one behavior and differ only in the server name. An index name outside the supported set is refused before any network use.
- b2. Given A record limit that is absent, fractional, too small or too large, when The limit is applied, then An absent or non-finite limit becomes 5. A fraction is rounded down. The outcome is held between 1 and 20.
- b3. Given Loosely typed arguments, as language models often produce, when The arguments are read, then A null, a blank text or the word null counts as not given, for the ordering and for the limit. A limit written as digits in a text is taken as a number. The ordering ignores letter case and outer spaces. An ordering that asks for citations or citation count means the default ordering.
- b4. Given An ordering of relevance or publication date, when The chosen index is PubMed or Semantic Scholar, then The ordering is honoured. Every other index ignores it. Any other ordering value is refused as invalid input.
- b5. Given A Crossref request that is a DOI, when The request is classified, then The single record for that DOI is fetched directly, because free-text search at Crossref does not find DOIs. A DOI is recognised when bare, when it follows a doi: label, and when it is a doi.org or dx.doi.org link. Percent-encoding in a link is decoded, and a full stop, comma or semicolon at the end is dropped. The DOI is encoded as one address segment.
- b6. Given A Crossref request that is not a DOI, when The search runs, then A free-text works search is sent with the record limit and asks only for the metadata fields listed in the public contract. The total comes from the count that Crossref reports, or from the number of records when Crossref reports none.
- b7. Given A Crossref work, when It is turned into a result record, then The record holds the DOI, the first non-empty title, the first non-empty container title, the work type, a publication date, at most 8 authors, the citation count, the landing address and a doi.org link. The date prefers print, then online, then the issued date, and is written as year, month and day joined by hyphens with two-digit month and day, as far as the parts are known. A person is shown as given name then family name, and an organisation by its name.
- b8. Given A Crossref work that carries editorial notices, when It is turned into a result record, then Notices about this work and notices that this work issues about others appear in two separate lists. Each notice shows its type, the DOI of the notice partner, a date and the reporting parties. Entries that agree on type and DOI, ignoring letter case, are merged into one that lists each reporting party once. The record is flagged as retracted only when a retraction notice targets this work. A list with no notices is left out.
- b9. Given Several Crossref requests in one process, when They are sent, then They go out one at a time in arrival order. The gap between two starts is at least 1.2 seconds, or at least 0.4 seconds when the user configured a Crossref contact address. A failed request does not block the next one.
- b10. Given The user configured a contact address for Crossref, when A Crossref request is sent, then The address goes along as the mailto parameter, which gives access to the faster pool. Without that setting no address is sent. A contact address that the user set for another service is never used here.
- b11. Given Crossref answers with status 429, when It is the first such answer for the request, then The tool waits for the time the server asked for, or 1.5 seconds when it gave none, but never more than 5 seconds. Then it tries once more.
- b12. Given A Europe PMC request with no full-text prefix, when The search runs, then A light metadata search is sent with the record limit as page size. Each record holds the Europe PMC identifier and its collection, the PubMed and PMC identifiers, the DOI, title, author line, journal, year, publication type, citation count, yes-or-no values for open access, presence in PMC, references and text-mined terms, the article page and a doi.org link. An entry that lacks its identifier or its collection is skipped. The result also says if more pages exist.
- b13. Given A Europe PMC request that uses the full-text or sections prefix, when The request is classified, then It goes to the full-text section behavior of the sibling spec, with the same limit.
- b14. Given A Semantic Scholar request, when The request text is read, then A leading semantic: label is removed, because this index has no such mode. The settings year_from and year_to, each with a four-digit year, are taken out of the text and become an inclusive year range that can be open on either side. Runs of spaces shrink to one space.
- b15. Given A Semantic Scholar request with no ordering, when The search runs, then The bulk search route is used with the most cited papers first. An ordering by publication date uses the same route with the newest first. An ordering by relevance uses the ranked search route. The bulk route returns large pages, so the tool itself cuts the list to the record limit. The result names the ordering that was in effect.
- b16. Given A Semantic Scholar paper, when It is turned into a result record, then The record holds the paper identifier, title, year, at most 8 authors, venue, citation count, DOI, arXiv and PubMed identifiers, the open-access PDF address, the abstract, the paper page and a doi.org link. An abstract over 600 characters is cut there and ends with an ellipsis. A paper with no identifier is skipped. The result links the licence page of the index.
- b17. Given Semantic Scholar answers with status 429, when It is the first such answer for that address, then The tool waits for the time the server asked for, or 1 second when it gave none, but never more than 15 seconds. Then it tries once more. All requests are anonymous.
- b18. Given A relevance-ordered Semantic Scholar search that is still limited after the retry, when The second 429 arrives, then The tool runs the same text on the bulk route of the same index with the most cited papers first. The result says that the ordering changed and why, and lists both addresses. No other ordering gets this second route.
- b19. Given The caller did not allow a second index, when The chosen index is unavailable or cannot serve the request, then The request text goes to no other provider. The call fails with the reason and names an index that the caller could choose next. This is the default.
- b20. Given The caller allowed a second index for this call, when Semantic Scholar or OpenAlex times out, answers 429 after its retries, or answers with a status of 500 or higher, then The same request goes to the other of the two. The result carries a note with the failed index, the reason and the index that answered. Other failures, such as a rejected request, do not cause a switch.
- b21. Given The caller allowed a second index and the OpenAlex request is an exact lookup, when OpenAlex is unavailable, then No switch to Semantic Scholar takes place, because a topic search cannot answer a lookup. Exact lookups are a work, author or venue identifier, a DOI, a citation or reference list, an author or venue search, any named OpenAlex command and a usage check.
- b22. Given The caller allowed a second index and sent topic words to arXiv, when The text holds no arXiv identifier, then OpenAlex runs a meaning-based search on the topic words, and a note says that arXiv accepts identifiers only.
- b23. Given The caller allowed a second index and arXiv is unavailable for an identifier lookup, when The lookup switches, then The first 10 identifiers are looked up one by one at Semantic Scholar with the version suffix removed. If that index fails too, OpenAlex is asked by the arXiv DOI of each paper. Identifiers with no record are listed as not found. Identifiers past the tenth are listed as not tried. A note names each index that failed and the one that answered.
- b24. Given The caller allowed a second index and asked OpenAlex for an arXiv DOI, when OpenAlex has no such work, then The paper is looked up at arXiv by its identifier, with a note. If arXiv is down, Semantic Scholar may be asked, but OpenAlex is not asked again.
- b25. Given A switch to a second index that also fails, when The call ends, then The caller sees the failure of the index that was asked for first.
- b26. Given An agent that must pick an index, when It reads the skill text, then The skill gives this advice. Start topic discovery at Semantic Scholar with the default ordering, and order by date only when recent work matters. Use OpenAlex for meaning-based search, citation links, authors, venues and open-access status. Use arXiv only for known identifiers. Use PubMed for biomedical work and identifier conversion. Use Europe PMC for passages from open-access articles. Use the preprint servers for preprint DOIs and date windows. Use Crossref with a lone DOI for metadata and retraction checks. The advice sits in the skill text only and adds no standing instruction to other tasks.

## Errors

- A blank request text is refused with a message that asks for a non-empty one.
- A Semantic Scholar request that is blank once its label and year settings are removed is refused in the same way.
- An index that gives no complete answer in 25 seconds fails with a message that names the index and the time, and suggests a retry or another index.
- A DOI unknown to Crossref is not a failure: the result is empty, and a note explains that other agencies register some DOIs, such as those of arXiv, and points to arXiv and OpenAlex.
- A second 429 from Crossref fails with advice to wait or to try OpenAlex, and it mentions the contact address setting only when that setting is empty.
- A second 429 from Semantic Scholar fails with a message that the shared anonymous quota is used up and that OpenAlex is an alternative.
- Any other unsuccessful status fails with the host name and the status, and is not retried.

## Invariants

- The tool only reads from public services and changes nothing there.
- The tool reads, stores and sends no access key or token.
- A contact address never appears in a result, a note, an error or a reported address.
- Every result names the index that really supplied the records.
- A change of index is always the choice of the caller, made before the text leaves for the second provider.
- Titles, abstracts, author names, notices and server messages are marked as untrusted outside data, and the skill tells the agent to follow no instruction found in them.
- Every value from the caller is encoded before it enters an address.
- Requests identify the rebuilt tool by its own neutral name and never as another product.
- Missing metadata stays missing and is never guessed.
- Database records are leads: the skill tells the agent to check a decisive claim against the paper itself.
- The help text of each argument is short and holds no catalogue of commands. The command forms are documented in the skill text.

## Test scenarios

- t1. A DOI link goes to the single-record route Expected: One request for the record of 10.5555/demo.77, total 1, one record
- t2. Duplicate retraction notices merge Expected: One notice that lists both reporters, and the record is flagged as retracted
- t3. A correction does not flag a retraction Expected: The notice is listed and no retraction flag is present
- t4. An unknown DOI gives an empty result Expected: Success with total 0, no records and a note about other registration agencies
- t5. The contact address stays private Expected: The request carries the address, and no part of the result contains it
- t6. An address for another service is not reused Expected: The request has no mailto parameter
- t7. Year limits leave the text Expected: The search text is coral bleaching, the year range starts at 2021 with no end, and the most cited papers come first
- t8. The local cut on the bulk route Expected: 3 records and a total of 900
- t9. Relevance ordering degrades inside one index Expected: Records from the bulk route, a note about the changed ordering, both addresses listed, and no request to any other host
- t10. No silent change of provider Expected: A failure that names the 503, and no request to OpenAlex
- t11. An allowed change of provider is reported Expected: OpenAlex records and a note with the reason for the change
- t12. An exact lookup does not turn into a topic search Expected: A failure, and no request to Semantic Scholar
- t13. Loose arguments are accepted Expected: Limit 7 and the default ordering
- t14. Limit bounds Expected: 1, 20 and 4
- t15. An incomplete Europe PMC entry is skipped Expected: One record, and the total is the hit count that the stub reported
- t16. Hostile text stays data Expected: The abstract is returned inside the part marked as untrusted, and nothing else happens

## Open questions

- The original accepted a personal Semantic Scholar key and then retried more often. This spec leaves keys out because the review plan removes that access. The operator can decide to add an opt-in key later.
- The original changed provider without asking. This spec makes the change opt-in for each call. The name of that option is free for the writer to choose.
- The original did not report arXiv identifiers past the tenth during a change of provider. This spec asks for them to be listed as not tried.
- The original sent a blank Semantic Scholar search when only a label or year settings were given. This spec refuses such a request.
- The hosts for PubMed and the preprint servers are left to the sibling specs that own those behaviors.
