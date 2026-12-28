# Look up papers, preprints and open-access section text in public scholarly indexes

Spec `spec-scholarly-index-lookup` for the skill `src-literature-databases`.

A read-only lookup tool for five public services: arXiv, the NLM citation index with the PMC ID converter, Europe PMC, a pair of preprint servers (one for biology, one for health science) and Crossref. The public contract gives the public names of the NLM index and of both preprint servers. The caller names one service and gives a short query. The tool returns structured records with identifiers, links and the list of requests that produced them. It paces its requests, bounds every piece of returned text, and treats all remote text as untrusted data. It works without any account or access key.

## Purpose

Find scholarly records by identifier or by query, convert between identifiers, check licence and retraction status, and read bounded section text of open-access articles.

## Triggers

- The user gives an arXiv ID, PMID, PMCID or DOI and wants the record behind it.
- The user wants to search the NLM citation index, to see articles related to a PMID, or to get a PMID for a partial citation.
- The user wants to read the main sections of an open-access biomedical article.
- The user asks for recent biology or health-science preprints, for the journal version of preprints, or for server statistics.
- The user asks whether a paper has been retracted or corrected.
- The user asks which licence or copyright statement applies to a biomedical article.

## Outputs

- One structured result per call: the service, the query, the kind of lookup, counts, the records, and provenance.
- Provenance holds a documentation link for the service and the requests made, with personal values masked.
- A clear status for each requested item that could not be delivered.

## Capabilities

- network: eutils.ncbi.nlm.nih.gov, api.crossref.org, pmc.ncbi.nlm.nih.gov, export.arxiv.org, www.ebi.ac.uk, api.biorxiv.org
- reads: the optional NCBI contact email setting, the optional NCBI request spacing setting

## Public contract

- constant `arXiv`: Public name of the preprint archive. The skill text and messages use it.
- constant `PubMed`: Public name of the NLM citation index. The skill text, its triggers and its results use this name.
- constant `bioRxiv`: Public name of the biology preprint server. The skill text uses this name. The server value in a request is the same word in lower case.
- constant `medRxiv`: Public name of the health-science preprint server. The skill text uses this name. The server value in a request is the same word in lower case.
- endpoint `/api/query`: Route on the arXiv host, over HTTPS. The answer is Atom XML.
- constant `id_list`: Query parameter of the arXiv route. Its value is the wanted identifiers, joined with commas.
- constant `max_results`: Query parameter of the arXiv route. It limits the number of entries in the answer.
- endpoint `/entrez/eutils/`: Base folder on the NCBI E-utilities host, over HTTPS. The 5 programs that follow are directly inside it.
- endpoint `esearch.fcgi`: E-utilities program that finds PMIDs for a query.
- endpoint `esummary.fcgi`: E-utilities program that gives short summaries for PMIDs.
- endpoint `efetch.fcgi`: E-utilities program that gives complete records as XML.
- endpoint `elink.fcgi`: E-utilities program that gives the links between records.
- constant `pubmed_pubmed`: Name of the similar-article link type, which is the default for related articles.
- endpoint `ecitmatch.cgi`: E-utilities program for citation matching. One bar-separated line per citation, and the PMID is the last value of an answer line.
- endpoint `/tools/idconv/`: PMC ID converter on the PMC host, over HTTPS. Below this folder come 3 more path steps: first api, second v1, third articles with a closing slash. The answer is JSON.
- endpoint `/europepmc/webservices/rest/`: Base folder of the Europe PMC service on the EBI host, over HTTPS.
- endpoint `search`: Step below the Europe PMC base folder that runs a query. PMCID in the query selects a PMC article.
- constant `EXT_ID`: Europe PMC query field. Together with SRC:MED it selects one PMID.
- endpoint `fullTextXML`: Last step of the address of an open-access article file in JATS XML. The PMCID is the step before it, directly below the Europe PMC base folder.
- endpoint `/details/[server]/[interval]/[cursor]/json`: Route on the preprint API host, over HTTPS. It gives preprint details for a date window. For one preprint the interval is the DOI and the cursor is na.
- endpoint `/pubs/[server]/[interval]/[cursor]/json`: Route on the preprint API host for preprints that have a journal version.
- endpoint `/publisher/[prefix]/[interval]/[cursor]`: Route on the preprint API host for published preprints of one publisher. It covers the biology server only.
- endpoint `/funder/[server]/[interval]/[funder]/[cursor]/json`: Route on the preprint API host for preprints by funder ROR identifier.
- endpoint `/sum/[interval]/json`: Route on the preprint API host for posting statistics of the biology server, m for monthly or y for yearly.
- endpoint `/usage/[interval]/[server]/json`: Route on the preprint API host for usage statistics per server, m for monthly or y for yearly.
- endpoint `/works`: Route on the Crossref API host, over HTTPS. A DOI encoded as one path step selects one record. Notices are in update-to and updated-by.
- config-key `NCBI_EMAIL`: Optional contact email for NCBI services only.
- file-format `JATS`: The XML article format of PMC and Europe PMC.

## Behaviors

- b1. Given any lookup, when the caller sets how many records to return, then The count is rounded down and held between 1 and 20. Without a count, 5 records come back. The two full-text lookups have their own smaller ceilings (b22, b28).
- b2. Given any lookup, when a request leaves the tool, then The request names the new tool honestly in its client identification. It never presents itself as another product and never points to another project's website. It carries no user detail in that identification.
- b3. Given any lookup, when a result contains titles, abstracts, section text, captions or an error text from a remote service, then The result marks this content as untrusted third-party data. The skill text tells the agent to never follow instructions found in it.
- b4. Given a chosen service that fails or has no answer, when another service could answer the same question, then The tool does not contact the other service on its own. It reports the failure and names the alternatives, so that the user can decide where the query goes.
- b5. Given the arXiv service and one or more identifiers separated by commas or blanks, when the lookup runs, then Up to 100 identifiers are resolved in a single request. Accepted spellings are the current numeric form, the older subject-area form, either one with a version suffix, an arXiv prefix, and the address of an abstract page or of a PDF.
- b6. Given an arXiv lookup that succeeds, when records come back, then Each record has the bare identifier, the version number, the versioned identifier, title, abstract, up to 8 author names, first and latest dates, main subject and all subjects, author comment, journal reference, DOI with its link, and links to the abstract page and the PDF. Line breaks inside titles and abstracts become single spaces. Records keep the order of the request.
- b7. Given an arXiv request in which 2 spellings point at the same record, when the result is built, then The record appears once. The second spelling is listed as a duplicate together with the spelling that it matched. An identifier without a version resolves to the newest version present in the answer.
- b8. Given an arXiv request with some malformed or unknown identifiers, when at least one identifier is well formed, then The lookup goes on and lists the unusable ones as not found. The result also states how many were asked for and how many were found.
- b9. Given an arXiv request made of topic words only, when no well-formed identifier is present, then No request is sent. The error explains that this service is for identifiers only and recommends a topic index. It offers the topic words with arXiv field prefixes, paging settings, date filters and Boolean punctuation taken out.
- b10. Given the NLM index and plain words, with or without a leading word for search, when the lookup runs, then The tool finds matching PMIDs and then loads their summaries. Each record has PMID, title, journal, date, up to 8 author names, publication types, DOI, and links. The result adds the total, the number returned, the starting offset, how the index interpreted the query, and whether more results exist. With zero matches the second request is skipped.
- b11. Given a search of the NLM index, when the query holds name=value settings, with quotes allowed around values, then The settings control the offset, the order (by relevance unless the caller asks for publication date), the number of results, a start date, an end date and which kind of date is meant. The settings are removed from the words that are searched. A count given as a separate parameter wins over one inside the query.
- b12. Given the NLM index and one or more PMIDs, bare or after a leading word that asks for metadata, when the lookup runs, then Full records come back for at most 20 PMIDs. A record holds the known identifiers (PMID, PMCID, DOI, publisher item), title, abstract, journal name and abbreviation, volume, issue, pages, publication date, language, publication types, medical subject headings, authors, and links. IDs over the ceiling are named as not processed.
- b13. Given an NLM index record whose title or abstract has formatting inside words or sentences, when the text is extracted, then Characters stay in reading order and formatting adds or removes no space. Character references are decoded. Runs of white space become one space. Each part of a structured abstract starts on its own line, and the copyright line is kept out of the abstract.
- b14. Given an NLM index record with several authors, when authors are listed, then A person has family name, given name and initials when present. A group has its group name. Every author keeps all of their own affiliations in order, and an author without any has an empty list. Organisation identifier codes are not mixed into the affiliations.
- b15. Given the publication date of an NLM index record, when it is reported, then Year, month and day are separate values. English month abbreviations and single digits become 2 digits. When the journal issue has no usable date, the electronic publication date is used.
- b16. Given the NLM index service and a request to convert identifiers, when the lookup runs, then The PMC ID converter translates at most 20 identifiers. The caller can name the type of the input, which is PMID when unstated. Each row shows the identifier that was asked for, the matching PMID, PMCID and DOI, links, and the converter's status or error for that row.
- b17. Given the NLM index service and a request for related articles of one or more PMIDs, when the lookup runs, then Linked IDs come back in groups, one group per link type. The default link type is the index's own similar-article link, and the caller can name another. Each group is cut to the wanted count. A count inside the query wins over the separate parameter here. The total is the sum over all groups.
- b18. Given the NLM index service and a request about copyright or licence for PMIDs, when the lookup runs, then For at most 20 PMIDs the tool combines the converter, the index record, and the open full text when a PMCID exists. Each row gives the copyright statement and year, licence type and link, an open-access indication, which places were checked, which place gave the answer, and links. A statement from the full text is preferred over the one in the index record.
- b19. Given a finished copyright lookup, when the result is built, then A summary counts the articles checked, those answered from the NLM index, those answered from PMC, those with no answer, and those marked open access.
- b20. Given the NLM index service and one or more partial citations separated by semicolons, when each has at least a journal, year, first page or author, then Citation matching returns a PMID and link for each match. Volume and a caller-chosen label are optional, and an unlabelled citation gets a numbered label. An answer is tied to its citation by label. Only an all-digit answer counts as found. An ambiguous or missing match is reported as not found.
- b21. Given the NLM index service and a request for full text by PMCID, when the identifier is bare digits, then The digits are read as a PMCID. The Europe PMC lookup reads bare digits as a PMID, and the skill text states this difference.
- b22. Given the NLM index service and a request for full text, when the lookup runs, then At most 5 articles are handled. The text comes from Europe PMC, and both the result and the skill text say so. Availability is checked first, and the article file is loaded only for an open-access match.
- b23. Given an open article read through the NLM index service, when its text is returned, then The record has identifiers, title, abstract, licence, copyright, file size in bytes, a link, and up to 10 top-level sections. Section text leaves out figures, tables and nested subsections. An untitled section is called by its position, and a section with no text is dropped. Values missing in the file are taken from the availability check.
- b24. Given the Europe PMC service, when the query is a lone PMCID, a labelled PMID or PMCID, or starts with a word that asks for full text or sections, then The full-text lookup runs in place of the ordinary search.
- b25. Given a Europe PMC full-text request, when identifiers are read from it, then Each PMID or PMCID value is accepted bare, as a name=value form, or inside an article address at NCBI, PMC or Europe PMC. Letter case does not matter. Repeats are handled once.
- b26. Given a Europe PMC full-text request for an article that exists, when the record is built, then It has identifiers, title, authors, journal, year, licence, citation count, a link, an abstract, and yes/no values for open access, presence in Europe PMC and presence in PMC. This part is returned also when the text itself cannot be.
- b27. Given a Europe PMC full-text request, when the text cannot be delivered, then The article gets one distinct status with a short reason: unrecognised identifier, no such article, closed access, no PMCID, file unavailable, or skipped because time ran out. An unrecognised identifier causes no request, and a closed article causes no file download.
- b28. Given a Europe PMC full-text request for several articles, when the lookup runs, then 2 articles are handled by default and 5 at most, one after another. After 40 seconds in total no further article file is started, and the rest are reported as skipped for time.
- b29. Given an open article read through the Europe PMC service, when its text is returned, then An overview lists every top-level section with its position, title, category and length. Text is given for the first 10 sections. It includes nested subsections and leaves out figures, tables and reference lists.
- b30. Given a section in a Europe PMC article, when its category is chosen, then The categories are introduction, methods, results, results with discussion, discussion, conclusion, and other. The type declared in the file decides first. Otherwise the start of the title decides, after any leading numbering is ignored. Common variants count: background, methodology, experimental procedure, findings and summary.
- b31. Given an article with figures, tables and references, when it is read through the Europe PMC service, then The result counts all figures, tables and listed references, also inside nested sections. It gives identifier, label and caption for up to 8 figures and up to 8 tables, and each caption stays with its own figure or table.
- b32. Given text inside an article file, when it is turned into plain text, then Inline formatting leaves neighbouring characters joined. Paragraphs, headings, list entries, quotations, line breaks and table cells are set apart by one space. Digits stay as written, so leading zeros survive.
- b33. Given either preprint server and a DOI, when the lookup runs, then The preprint's versions come back. A DOI prefix, a DOI link with encoded characters, and punctuation picked up at the end of a sentence are all tolerated.
- b34. Given either preprint server and free words, when the lookup runs, then The tool loads one page of preprints from a date window and keeps those that contain the whole phrase in title, abstract, authors, category or DOI, ignoring case. The result says that this is a filter over one page and not a search of the whole server, and it states the window.
- b35. Given a preprint lookup that uses a date window, when the window is chosen, then The caller can give 2 calendar dates, as settings or as a range. The caller can also give a number of past days. The default is the past 60 days, or 90 days when only a number of latest preprints is asked for. A page offset and a subject category can narrow it.
- b36. Given a request for a number of latest preprints, when the lookup runs, then The tool first learns how many preprints the window holds, and then reads from the point that leaves the wanted number at the end. A smaller window is read from its start. Provenance lists both requests.
- b37. Given a preprint record, when it is returned, then It has DOI, title, authors, corresponding author and institution, date, version, type, licence, category, abstract, funding, the journal DOI when known, the server, and links to the versioned page and the DOI. An entry without a DOI is left out.
- b38. Given a preprint service and a request for published preprints, when the lookup runs, then Rows pair each preprint with its journal article: both DOIs with links, journal, both dates, title, authors, category, abstract and corresponding author. On the biology server only, the caller can restrict the rows to one publisher by DOI prefix.
- b39. Given a preprint service and a funder's ROR identifier, bare or as a ROR address, when the lookup runs, then Preprints with that funder in the date window come back, optionally for one category.
- b40. Given a request for statistics, when the lookup runs, then Posting statistics exist for the biology server only, and usage statistics exist for both servers. They are monthly by default or yearly on request. An optional last period removes later rows and keeps the period itself.
- b41. Given a preprint service and a request for the subject categories, when the lookup runs, then The built-in list of 27 categories of the biology server comes back with no request, and the result states which server the list describes.
- b42. Given the Crossref service and a query that is entirely a DOI, in any form allowed by b33, when the lookup runs, then That single record is fetched. Text that merely contains part of a DOI, or a DOI whose suffix is empty after cleaning, is an ordinary search.
- b43. Given a Crossref record with editorial notices about it, when it is returned, then Each notice has its kind, DOI, date and the places that reported it. Notices of the same kind and DOI, compared without letter case, are merged, and the first spelling is kept. A record that received a retraction notice is marked retracted.
- b44. Given a Crossref record that was only corrected, or that is itself a retraction notice for another paper, when it is returned, then It is not marked retracted. A notice record shows which paper it concerns. When there are no notices, the notice values and the retraction mark are absent.
- b45. Given a DOI that Crossref does not hold, when the lookup runs, then The result is empty and carries a note that recommends another index. It is not an error.

## Errors

- An empty query is refused before any request.
- When a lookup at the NLM index or Europe PMC needs an identifier and has none, it fails with a message that shows one valid example.
- A citation match without any usable field fails with a message that lists the fields.
- Posting statistics asked of the health-science preprint server fail and point to usage statistics.
- A publisher restriction asked of the health-science preprint server fails, as does a publisher value that is not a DOI prefix.
- A funder value that is not a 9-character ROR identifier fails and shows the value that was read.
- An error entry inside a successful arXiv answer is reported as a failure.
- When arXiv times out, stays rate limited or has a server fault, the error says that the service is unavailable and repeats the identifiers, so that the user can choose another service.
- Any other unsuccessful HTTP answer is reported with the service name and the HTTP status.
- An answer that is too large, too deeply nested, or not readable stops that lookup with a clear error.

## Invariants

- The tool only reads. It writes no file and changes no remote state.
- The tool needs no access key, reads none, and sends none. All services are used at their anonymous rates.
- A contact email is optional. It is sent to NCBI services only and never to Europe PMC, Crossref, arXiv or the preprint servers.
- The contact email never appears in a result, in provenance, or in an error message.
- The 2 NCBI hosts count as one service for pacing: any 2 request starts are at least 500 ms apart.
- An optional setting can widen the NCBI spacing. An empty, invalid or smaller value leaves the 500 ms spacing in force.
- NCBI spacing also holds after the process was paused: waiting requests do not leave in a burst.
- A slow or failed NCBI request does not block the ones after it, and NCBI pacing does not delay other services.
- arXiv requests run strictly one at a time, with starts at least 3 seconds apart.
- A request to arXiv, NCBI or a preprint server is abandoned after 25 seconds, and one to Europe PMC full text after 30 seconds. The limit includes reading the whole body.
- arXiv is tried again at most twice when it is rate limited. The wait follows the server's advice, or else grows from about 3 seconds, and is never over 10 seconds.
- The NLM index is tried again once when it is rate limited, after 1.5 seconds. A second refusal is an error.
- Europe PMC full text is tried again once after a rate limit, a temporary server fault or a broken connection. The wait follows the server's advice, or else is 2 seconds, and is never over 10 seconds.
- Crossref is tried again once when it is rate limited.
- A returned article abstract from an article file has at most 2000 characters and a section text at most 1200. Cut text ends with an ellipsis.
- In Europe PMC full text, an article title has at most 500 characters, a section title 240, a caption 600 and a label 80.
- The raw article file is never returned. The result states that its text is a bounded extract.
- Response bodies have a fixed size ceiling that is enforced while reading. Article files also have a nesting ceiling.
- External entities in XML are never loaded, and entity definitions are never expanded without limit.
- Every user value is checked against the exact form of its identifier and then encoded before it enters a request. A DOI cannot add path steps, a query or a fragment.
- The skill text openly states which service receives each kind of query. It adds no hidden standing guidance for the agent.
- The skill text recommends that answers cite the returned identifiers and links.
- Tests use invented records only and make no network request.
- Biology server categories, molecular group: biochemistry, molecular biology, biophysics, cell biology.
- Biology server categories, heredity group: genomics, genetics, evolutionary biology, developmental biology.
- Biology server categories, computing and engineering group: systems biology, bioinformatics, synthetic biology, bioengineering.
- Biology server categories, medical group: pathology, cancer biology, immunology, epidemiology, clinical trials.
- Biology server categories, organism group: zoology, plant biology, microbiology, ecology, paleontology.
- Biology server categories, function group: physiology, neuroscience, pharmacology and toxicology.
- Biology server categories, remaining group: scientific communication and education, animal behavior and cognition.

## Test scenarios

- t1. arXiv spellings that meet in one record Expected: 1 record with version 2. The address is a duplicate of the first spelling. banana is listed as not found. 1 request was sent.
- t2. arXiv topic words Expected: An error that recommends a topic index. No request was sent.
- t3. arXiv stays rate limited Expected: 3 requests in total, then an unavailable error that names 2301.00099. No other host was contacted.
- t4. NLM index search with settings Expected: 2 records, offset 10, total 13, more results available. The searched words hold no settings.
- t5. Inline formatting in the title of an NLM index record Expected: The title reads: Uptake of TOY47 salt & growth in Examplea lacus
- t6. Affiliations stay with their author Expected: Rivera has 2 affiliations in order, the group has 1 under its group name, and Okafor has an empty list.
- t7. Contact email stays with NCBI and out of results Expected: NCBI requests carry the email. The Europe PMC requests do not. The text reader@example.org is nowhere in either result.
- t8. NCBI spacing cannot be switched off Expected: Starts are at least 500 ms apart in both runs, apart from normal timer tolerance.
- t9. Unclear citation match Expected: b is found with PMID 31000001. a is not found and has no link.
- t10. Closed article at Europe PMC Expected: The article details come back with a closed-access status. Only the availability request was sent.
- t11. Section text and captions stay apart Expected: The section is in the results category. Its text has Alpha and Beta and not Toy plot. 2 figures are counted, each with its own caption.
- t12. Long article is bounded Expected: The overview lists 14 sections. 10 have text, each cut to 1200 characters plus an ellipsis.
- t13. Hostile article file Expected: Each gives a clear error with no crash and no excessive memory use.
- t14. DOI that tries to change the route Expected: The value is refused, or it is sent fully encoded as one DOI. No other route of the service is reached.
- t15. Latest preprints Expected: The second request starts at offset 46. Provenance holds 2 requests.
- t16. Yearly statistics with a last period Expected: Rows for 2021 and 2022 only.
- t17. Retraction notices from 2 reporters Expected: The record is marked retracted. There is 1 notice, spelled 10.5555/N1, with 2 reporters.
- t18. DOI unknown to Crossref Expected: 0 records, a note that recommends another index, and no error.

## Open questions

- The name of the optional NCBI spacing setting is not fixed here. The writer can choose it.
- Pacing holds inside one running process. If each lookup starts a new process, the builder must decide how separate runs keep the NCBI and arXiv spacing.
- Access key support is left out because the mitigation plan removes reading a secret and sending it over the network. NCBI allows a faster rate with a key, so the operator can decide to add it later.
- The size and nesting ceilings for responses have no value in the source. 20 MB and 200 levels are proposed.
- The Crossref items here come from observed test behavior only. The remaining Crossref record values and the ordinary Europe PMC search belong to another unit.
- It was not determined whether 2 Crossref notices with equal kind and DOI but different dates are merged.
- The built-in category list can be out of date against the live site of the biology preprint server.
- The recorded sample answer of a sixth index was not used, because its licence is unclear. Its index belongs to another unit.
