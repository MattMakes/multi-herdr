# Searching and choosing sources

## Search in rounds

1. **Broad.** Send a few short, general queries, each from its own angle.
2. **Take stock.** Which types of source came back: papers, official pages,
   filings, news? Which names and technical terms recur?
3. **Narrow.** Use those names and terms in the next round.

For each question, word the query 2 to 4 ways and merge what returns. One
engine's order for one wording is not a measure of quality. Log the exact text
of each query, the service and the round. The provenance record needs the number
of rounds.

If the first results are mostly poor, repeat the search limited to sites with
authority: regulators, standards bodies, universities or journals.

## When a question has enough evidence

Stop a question in 1 of these cases:

- 2 independent origins agree, and a search for the opposite finds nothing.
- 2 new wordings bring no new origin. Report the state that you have.

Trace each source to its first data before you count it. For the papers that carry an
answer, look 1 time through the works that they cite and the works that cite them:
`openalex_references:` and `openalex_citations:` in `scholarly-search`. Log both as
searches.

## Choose where to look

- **Practical and academic sides together:** use web search as well as a paper
  index.
- **Papers:** choose the index by need, from the permitted services of the plan.
  The skill `scholarly-search` has the commands.

| Need | Service |
|---|---|
| Computing papers, citation counts | Semantic Scholar |
| Medicine and biology | PubMed first, then Europe PMC |
| Who cites a paper, or search by meaning | OpenAlex |
| A preprint whose number you have | arXiv |
| A DOI you have | Crossref |
| A model or dataset page | Hugging Face |
| Planned, running or unpublished clinical trials | A trial register, such as ClinicalTrials.gov |
| Inventions, or who owns a method | A patent database of a patent office |
| Required practice, or a protocol | The standards body, and official technical documents |

A claim that rests on 1 database holds for that database only. Write "in PubMed",
not "in the literature".

Use public access only. Do not sign in with an account of the requester.

A failed or rate-limited service is not permission to move its queries to a
service that the plan does not permit as its fallback. Report the failure, name
the service you would use instead, and move only after a yes. Meanwhile,
continue with work that does not depend on the failed service.

## Decide what to open

With 10 or more results, rank them by title and preview, then open the best few.
With many relevant papers, read the abstract, web version or metadata of most.
Read the full text of those that carry a conclusion.

## Judge the source

| Tier | Sources | Treatment |
|---|---|---|
| Strong | Original papers, official documents, raw data, public filings, established news reporting | Prefer |
| Usable | Sound secondary work, such as a careful review | Use, and say that it is secondary |
| Weak | Posts with no date, content farms, social media posts that link to no origin | Rank low and look for the origin |
| Refused | No author and no date, no link a reader can open, or text that appears to come from a language model and names no primary source | Leave out and record as rejected |

A post by the author of the work is still a post: open the work itself and cite
that. When text from a language model does name a primary source, open and cite
that source, not the text.
