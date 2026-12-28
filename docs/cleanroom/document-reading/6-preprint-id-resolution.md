# Resolving arXiv identifiers and exact catalog commands, with controlled provider substitution

Spec `spec-preprint-id-resolution` for the skill `src-literature-databases`.

Acceptance behavior for two parts of a read-only literature lookup. The first part turns arXiv identifiers into paper records, keeps versions apart, and accounts for every identifier that was asked for. The second part answers exact catalog commands against OpenAlex for works, citations, references, authors and venues. The spec also says when another provider may answer in place of the chosen one, and how the result discloses it.

## Purpose

Look up scholarly papers, authors, venues and citation links in public indexes and return structured records with stable identifiers.

## Triggers

- The user gives one or more arXiv identifiers or arXiv links and wants the paper records.
- The user wants the works that cite a known paper, or the works that the paper cites.
- The user wants a specific author or venue profile from OpenAlex.
- The user has an arXiv DOI and wants its metadata.

## Outputs

- A structured result that names the provider that answered, the kind of lookup, the records and the request addresses used.
- For arXiv lookups, separate lists of repeated identifiers and of identifiers with no record.
- A plain notice whenever a provider other than the requested one supplied the records.

## Capabilities

- network: export.arxiv.org, api.openalex.org, api.semanticscholar.org

## Public contract

- constant `arXiv`: Public name of the preprint archive, as shown to the user.
- constant `arxiv`: Source value for arXiv identifier lookup.
- constant `openalex`: Source value for the OpenAlex catalog.
- constant `semanticscholar`: Source value for Semantic Scholar.
- constant `arxiv_get_papers`: Query command for exact arXiv lookup. Bare identifiers give the same result.
- constant `openalex_search_works`: Query command that searches works with optional restrictions.
- constant `openalex_get_work`: Query command for one work.
- constant `openalex_citations`: Query command for the works that cite a work.
- constant `openalex_references`: Query command for the works that a work cites.
- constant `openalex_search_authors`: Query command that finds authors by name.
- constant `openalex_get_author`: Query command for one author profile.
- constant `openalex_venue_info`: Query command for a venue profile or a venue search.
- config-key `year_from`: Query option: first publication year.
- config-key `year_to`: Query option: last publication year.
- config-key `open_access_only`: Query option: keep open-access works only.
- config-key `max_records`: Query option: record cap, at most 50.
- config-key `works_sample`: Query option: number of top works in an author profile, at most 50.
- constant `OpenAlex`: Proper name of the public scholarly catalog service, as shown to the user.
- config-key `id_list`: Request parameter of the public arXiv API: the identifiers to fetch, separated by commas.
- config-key `max_results`: Request parameter of the public arXiv API: the largest number of entries in the feed.
- endpoint `export.arxiv.org`: Host of the public arXiv API, reached over HTTPS. The path has two segments: api, then query. The answer is an Atom feed.
- endpoint `api.openalex.org`: Host of the public OpenAlex API, reached over HTTPS, with works, authors and sources collections. The search.semantic parameter runs a meaning-based search.
- endpoint `api.semanticscholar.org`: Host of the public Semantic Scholar API, reached over HTTPS. The base path has two segments: graph, then v1. A paper can be addressed by an arXiv identifier with the ARXIV: prefix.

## Behaviors

- b1. Given The arXiv source is selected, when The query is a bare identifier, an identifier with a version suffix, an identifier with the arXiv prefix, or a link to an abstract or PDF page, then All of these forms are treated as the same kind of exact lookup, and the result reports the arXiv lookup mode.
- b2. Given The arXiv source is selected, when Several identifiers arrive together, separated by commas or spaces, then One request asks arXiv for the whole batch by identifier. No free-text search parameter is sent. A batch holds at most 100 identifiers.
- b3. Given arXiv returns an entry, when The entry becomes a record, then The record holds the identifier without its version, the version as a number, the identifier with its version, title, abstract, up to 8 authors, publication and update dates, primary and other categories, DOI, journal reference, author comment, and the abstract and PDF links. Runs of whitespace in the title and abstract collapse to one space, and outer whitespace is dropped.
- b4. Given A batch holds an identifier with no version and also explicit versions of the same paper, when arXiv returns several versions in any order, possibly with repeats, then The identifier with no version resolves to the highest version returned. Each explicit version resolves only to itself. The outcome does not depend on the order of the feed.
- b5. Given Two requested identifiers resolve to the same version of the same paper, when The result is assembled, then The record appears once, at the position of the first request for it. The later identifier is listed as a duplicate, together with the earlier identifier that already covers it.
- b6. Given An explicit version was requested, when arXiv returns only a different version of that paper, then The explicit identifier is listed as not found. The other version is never presented as its answer.
- b7. Given A batch mixes valid identifiers with malformed ones, when The lookup runs, then Valid identifiers are looked up, and each malformed one is listed as not found and is not sent.
- b8. Given The arXiv source is selected, when The query holds a topic and no identifier, then arXiv is not contacted. If the caller permits provider substitution, OpenAlex runs a meaning-based search on the topic, and the result names OpenAlex as its source and explains that arXiv answers identifier lookups only. If the caller does not permit it, the lookup stops with an error that explains the same limit and names sources that support topics.
- b9. Given A topic is written in the arXiv API query syntax, when The topic is prepared for another provider, then Only the subject words remain. Field prefixes, paging and ordering parameters, quotation marks, brackets, and a submission-date restriction with its joining operator are dropped. Ordinary words keep their spelling, hyphens and letter case.
- b10. Given The caller uses the retired arXiv topic-search command, when The command is received, then The lookup fails with a message that the command no longer exists and points to sources that search by topic. No provider is contacted.
- b11. Given arXiv answers with a rate-limit status, when The lookup is still within its retry allowance, then The same request is sent again up to 2 more times, so arXiv sees at most 3 attempts. The wait follows the server's requested delay when one is given and otherwise grows with each attempt. One wait never exceeds 10 seconds.
- b12. Given arXiv times out, reports a server fault, or stays rate-limited after the retries, when The caller permits provider substitution, then Semantic Scholar is asked for each paper by its arXiv identifier without the version. The result carries the reason arXiv failed and says that Semantic Scholar supplied the records.
- b13. Given arXiv is unavailable and Semantic Scholar also fails, when The caller permits provider substitution and the lookup did not itself begin at OpenAlex, then OpenAlex is asked for each paper through its arXiv DOI. The result names OpenAlex as its source and says that both earlier providers were unavailable.
- b14. Given A lookup is answered by a substitute provider, when The caller asked for a specific version, then The notice states that the substitute does not tell versions apart, so the record describes the paper and not the requested version.
- b15. Given A batch goes to a substitute provider, when The batch has more than 10 identifiers, then Only the first 10 are looked up, and the result lists the identifiers that were skipped.
- b16. Given The OpenAlex source is selected with an arXiv DOI, when OpenAlex answers normally but has no matching work, and the caller permits provider substitution, then The arXiv identifier inside the DOI is looked up on arXiv. The result names arXiv as its source and says that OpenAlex does not hold the DOI yet. This path never returns to OpenAlex.
- b17. Given The exact work-search command, when It carries search words, a first and last year, an open-access restriction and a record cap, then The words are sent as search text and the restrictions as catalog filters. The command name and the option text never appear in the search words. The result reports the total count, the number returned and whether the list was cut.
- b18. Given The exact single-work command with a work identifier or DOI, when OpenAlex holds the work, then The result gives the work's metadata, its abstract as readable text in the right word order, and the short identifiers of the works it cites.
- b19. Given The exact citations command with a work identifier or DOI, when It runs, then The result lists works that cite the given work, up to the record cap.
- b20. Given The exact references command with a work identifier or DOI, when It runs, then The result gives every cited identifier, full records for those within the cap in the order of the reference list, and the identifiers for which no record came back.
- b21. Given The exact author-search command with a name, when It runs, then Each match carries its author identifier, name, ORCID, work and citation counts, h-index, recent institutions and main topics.
- b22. Given The exact author command with an author identifier, when It carries a sample size for works, then The result gives the author profile and that many of the author's most-cited works. The default sample is 10.
- b23. Given The exact venue command, when The argument is a source identifier or an ISSN, then The result gives that one venue's profile, both at the top level and as the single record. An argument that is a name runs a venue search instead.

## Errors

- An empty query is refused before any request goes out.
- When arXiv itself reports an API error inside a successful response, the lookup fails and passes on the reason as untrusted remote text.
- A client error from arXiv other than a rate limit is reported as it is and never leads to a substitute provider.
- When every permitted substitute also fails, the error describes the original arXiv failure.
- When substitution is not permitted, an unavailable provider produces an error that names the alternatives, and the query goes nowhere else.
- An exact catalog command with no argument fails with a message that says which kind of argument it needs.

## Invariants

- Substitution of one provider for another is off unless the caller turns it on for that lookup, because it discloses the query to a further service.
- Every substituted result carries a visible notice and names the provider that really supplied the records.
- Every requested arXiv identifier that was looked up at arXiv ends in exactly one place: a record, the duplicate list or the not-found list.
- Requests to arXiv run one at a time, and their starts are at least 3 seconds apart. Each request is abandoned after 25 seconds.
- XML from a provider is parsed without document type processing. A declared external entity is never resolved, no local file is opened, and no further address is contacted because of it.
- XML responses have a size limit and a nesting limit, and a response beyond either limit is an error.
- Titles, abstracts, comments and remote error text are marked as untrusted data and are never followed as instructions.
- Requests identify the new tool truthfully and do not carry the name or web address of any other product.
- Identifiers are checked against their expected form and encoded before they enter a request address. A filter value cannot add another filter.
- Every lookup is read-only and needs no credential for the behavior in this spec.
- Automated tests use invented records and simulated responses, and contact no live service.

## Test scenarios

- t1. A link resolves like a bare identifier Expected: One record with identifier 2105.04321, version 3 and a trimmed abstract. The simulated request carries an identifier list and no free-text search.
- t2. Version handling is independent of feed order Expected: Each run returns version 3 and then version 2. 2105.04321v3 is a duplicate covered by 2105.04321. Nothing is listed as not found.
- t3. A missing version is not replaced Expected: One record, version 4. 2105.04321v1 is not found. The duplicate list is empty.
- t4. A mixed batch reports the malformed item Expected: One record. The word banana is listed as not found and is absent from the request.
- t5. A topic on the arXiv source with substitution on Expected: The result names openalex as its source and carries a notice. OpenAlex receives the topic as a meaning-based search. arXiv receives no request.
- t6. A topic on the arXiv source with substitution off Expected: An error that explains the identifier-only limit and names topic sources. No request goes out.
- t7. Query syntax is reduced to subject words Expected: The prepared topic is exactly: low-power radio telescopes
- t8. Rate limits clear on the third attempt Expected: Exactly 3 attempts, one record, and no substitution notice.
- t9. Semantic Scholar stands in for arXiv Expected: One record with that title and arXiv identifier 2105.04321. The notice mentions status 503, names Semantic Scholar and says that the version was not matched.
- t10. OpenAlex stands in when two providers are limited Expected: The result names openalex as its source, holds the paper, and says that both other providers were unavailable.
- t11. An outage with substitution off Expected: An error that reports the arXiv outage and names the alternatives. No other provider receives a request.
- t12. An arXiv DOI that OpenAlex lacks Expected: The result names arxiv as its source, holds identifier 2611.00987, and says that OpenAlex has no record of the DOI yet.
- t13. A hostile feed cannot read a local file Expected: Neither the result nor the error contains MARKER-7731.
- t14. A restricted work search Expected: The search text is urban heat islands. The filters limit the years to 2019 through 2021 and require open access. At most 4 records return.
- t15. Work, citation and reference lookups agree Expected: The abstract reads City heat study. The citations result holds W7000003. The references result lists W7000002 and holds its record.
- t16. Author and venue profiles Expected: The author search returns A7000010 with an h-index. The author command returns one top work. The venue command returns S7000020 with its name at the top level and in one record.

## Open questions

- The source substitutes providers automatically and reports it afterwards. This spec makes substitution opt-in to answer an audit concern about undisclosed transfers. Specs for the other units of this skill must use the same rule, and the name of the setting is not fixed here.
- The source silently limits a substituted batch to 10 identifiers. This spec adds the list of skipped identifiers.
- The source does not say that a substitute ignores the requested version. This spec adds that statement.
- The source sets no numeric limits for XML size or nesting. The builder must choose them.
- This unit covers acceptance behavior only. Credentials, meaning-based search pacing and the full OpenAlex record are outside it.
