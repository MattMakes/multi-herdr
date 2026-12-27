# Acceptance behavior of the single search entry point over many scholarly indexes

Spec `spec-multi-source-search-acceptance` for the skill `src-literature-databases`.

Defines what a caller can observe when 1 read-only search operation serves the biomedical, general scholarly and preprint indexes listed in the public contract: which service gets contacted, what each record holds, how loosely formed arguments are tidied, how requests are spaced, and how a failure reads. All checks run offline against canned replies.

## Purpose

Give an agent one read-only way to query several scholarly indexes and get back records with stable identifiers and a trace of where they came from.

## Triggers

- The user wants papers on a biomedical subject from the NCBI literature index.
- The user has a DOI or a phrase and wants Crossref or Europe PMC metadata.
- The user has an arXiv identifier and wants the record behind it.
- The user wants recent biology or health-science preprints, or the preprint behind a DOI.

## Outputs

- A structured result that names the index used, the number of records returned, the records, and the request addresses with private values taken out.
- The same result as readable text for the agent.

## Capabilities

- network: eutils.ncbi.nlm.nih.gov, api.crossref.org, www.ebi.ac.uk, export.arxiv.org, api.biorxiv.org
- reads: The optional contact address settings for NCBI and for Crossref, from the environment.

## Public contract

- constant `arXiv`: Public display name of the index arxiv.
- config-key `source`: Required argument that selects the index.
- config-key `query`: Required argument with words, an identifier or a DOI.
- config-key `limit`: Optional argument for the most records wanted.
- config-key `sort`: Optional argument for the order of the records.
- constant `pub_date`: Order value: newest first.
- constant `relevance`: Order value: best match first.
- constant `pubmed`: Index value for the NCBI biomedical literature index.
- constant `crossref`: Index value for Crossref.
- constant `europepmc`: Index value for Europe PMC.
- constant `arxiv`: Index value for arXiv.
- constant `biorxiv`: Index value for the biology preprint server.
- constant `medrxiv`: Index value for the health-science preprint server.
- constant `openalex`: Index value for the open catalog of scholarly works.
- constant `semanticscholar`: Index value for Semantic Scholar.
- constant `PubMed`: Public display name of the index pubmed.
- constant `bioRxiv`: Public display name of the index biorxiv.
- constant `medRxiv`: Public display name of the index medrxiv.
- constant `OpenAlex`: Public display name of the index openalex.
- constant `citationCount`: Tolerated order spelling, in the form of the Semantic Scholar web API field.
- constant `citation_count`: Tolerated order spelling with an underscore.
- endpoint `eutils.ncbi.nlm.nih.gov`: Public host of the NCBI E-utilities web API.
- config-key `NCBI_EMAIL`: Optional environment setting with the contact address for NCBI only.
- config-key `CROSSREF_MAILTO`: Optional environment setting with the contact address for Crossref only.
- endpoint `ESearch`: NCBI E-utilities service that finds PMIDs.
- endpoint `ESummary`: NCBI E-utilities service that returns record summaries.
- file-format `Atom`: XML feed format of arXiv replies.

## Behaviors

- b1. Given The caller picks the index pubmed and gives a subject, a record limit and an order., when The search runs., then Two NCBI calls happen in sequence. The first finds matching PMIDs with the requested order and limit. The second asks for summaries of all found PMIDs together, joined by commas.
- b2. Given The NCBI summaries for a pubmed search have arrived., when The records are built., then They follow the order of the PMID list. Each has a PMID, a title, a journal, a date, at most 8 author names and a link to the public NCBI page of that PMID. A DOI appears only if the summary has one. The full journal name wins over the short one.
- b3. Given The search for PMIDs finds nothing., when The first call ends., then The summary call is skipped and the result is empty with a count of 0.
- b4. Given The user has configured a contact address for NCBI., when A call for the index pubmed is sent., then NCBI receives that address and a tool label that names this skill. No other service receives the address, and the reported request address leaves it out.
- b5. Given The caller picks Crossref and gives plain words., when The search runs., then One call asks for as many rows as the limit allows. A record gives the DOI, the first title, the first container title, a date, up to 8 authors, the times cited, the type and a link.
- b6. Given The caller picks Europe PMC and gives plain words., when The search runs., then One call asks for the short record form. A record gives its PMID, PMCID and DOI where known, open-access state, and a Europe PMC article link formed from the record's collection code and identifier. The result says that more records exist when the service supplies a cursor for a next page.
- b7. Given The caller picks arXiv and gives only an identifier, with or without a version., when The lookup runs., then The identifier goes to the identifier lookup of the arXiv API with its version kept. The record gives the identifier with its version, title, summary, authors, main subject class, abstract page and PDF link.
- b8. Given The caller picks 1 of the 2 preprint indexes, biorxiv or medrxiv, and gives a plain word., when The search runs., then The preprint service has no word search, so the tool fetches postings from the last 60 days and keeps those with the word, in any letter case, in the title, abstract, authors, subject or DOI. The result labels this mode as a recent-window filter.
- b9. Given The caller gives a DOI, and the index is biorxiv or medrxiv., when The lookup runs., then The tool asks the chosen server for that DOI directly, applies no word filter, and labels the mode as a DOI lookup.
- b10. Given Several Crossref searches start together in one process., when They are sent., then Only 1 is in flight at any moment. Successive starts are at least 400 ms apart when a Crossref contact address is set, and at least 1200 ms apart when it is not.
- b11. Given arXiv answers a lookup with status 429., when The tool handles that answer., then It waits and sends the lookup again, at most 2 extra times. Each wait is no longer than 10 seconds. Starts of arXiv calls are never closer than 3 seconds. A good second answer gives a normal result.
- b12. Given The caller passes null, an empty string or the word null for the order or the limit., when The arguments are checked., then That argument counts as not given, and the default applies.
- b13. Given The order has capital letters or outer spaces, or the limit is a string of digits., when The arguments are checked., then The order is trimmed and put in lower case, and the limit becomes a number, before validation.
- b14. Given The caller asks for an order by times cited, with the word citation, its plural, or 1 of the 2 citation-count spellings in the public contract., when The arguments are checked., then The order is dropped without an error, because Semantic Scholar already ranks by times cited when no order is given.
- b15. Given An agent reads the short description of the tool., when It decides which index to use., then Every supported index appears in the description under its public display name. The public contract gives the display names that have special letter case.

## Errors

- When a service answers with a failure status, the call fails with a message that holds the host name, the numeric status and the status phrase. It holds no key and no contact address.
- An order other than the 2 accepted values fails validation, and the message names the order argument.
- A blank query is refused before any network call.
- When a service stays silent for 25 seconds, the call stops and the message names the chosen index and suggests a retry or a different index.

## Invariants

- The operation only reads from remote services and changes nothing on them.
- The record limit is 5 when absent and always stays from 1 to 20.
- Every result names the index that supplied its records.
- A failed call does not block later calls that wait for the same service.
- Remote titles, abstracts and error phrases are untrusted data, and the result marks them so. The agent never follows directions found in them.
- A DOI with a dot segment, a question mark or a fragment mark cannot change the route of a request. The tool rejects or encodes such input.
- Requests identify this skill by its own neutral name and never claim to be another product.
- Tests replace the network layer with canned replies, use invented records, and put back every changed setting afterwards.

## Test scenarios

- t1. Biomedical search in 2 steps. Expected: 2 records in the order 900001, 900002. The first has DOI 10.5555/fin.1 and the second has none. Call 1 carries pub_date and the contact address. Call 2 asks for 900001,900002. The reported addresses do not show lab@sample.test.
- t2. Biomedical search with no match. Expected: 1 network call, 0 records and a total of 0.
- t3. Crossref word search. Expected: The call asks for 1 row. The record has that DOI and title.
- t4. Europe PMC search with a further page. Expected: The call asks for the lite form. The record has PMID 70000001, PMCID PMC7000001 and a link to the MED article 70000001 on europepmc.org. The result reports that more records exist.
- t5. arXiv lookup of a fixed version. Expected: The lookup sends 2502.04321v3. The record keeps version 3, shows cs.DL as the main class and gives the PDF link from the feed.
- t6. Recent biology preprints filtered by a word. Expected: Only the lichen posting returns, and the mode is the 60-day window filter.
- t7. Health-science preprint lookup by DOI. Expected: The posting returns with the same DOI, and the mode is a DOI lookup.
- t8. Spacing of parallel Crossref calls. Expected: Never more than 1 call is open. Each start is 400 ms or more after the start before it, less a small timer tolerance.
- t9. Readable service failure. Expected: The call fails. The message has the Europe PMC API host, 502 and Bad Gateway.
- t10. Tidying of optional arguments. Expected: Set 1 has no order. Set 2 has order pub_date and the number 7. Set 3 has no order. Set 4 is refused with a message about the order.
- t11. arXiv recovery after a rate limit. Expected: Exactly 2 calls, the second at least 3 simulated seconds after the first. The search ends without an error and lists the identifier as not found.

## Open questions

- This unit checks the entry point only. Searches of the indexes openalex and semanticscholar, and any switch to a second index after a failure, belong to other units.
- The original tool label carries the vendor's product name. The builder must choose a neutral tool name and a neutral NCBI tool label.
- The original sent the NCBI contact address to Crossref when no Crossref address was set, and showed addresses in reported requests. This spec changes both on purpose, to follow the audit.
- It is not known whether Europe PMC also sends a cursor with its last page. If it does, the more-records signal can be true when nothing remains.
