# Index lookups

Read this before step 4 of the workflow. All requests are plain GET requests
that a page reader can open. Send only the identifier. Do not add an email
address, a name or a key unless the caller supplied it for this use.

If you have a shell and the skill `scholarly-search`, use its commands. They do
the same lookups and keep the request pace inside a run. Unpack the tool as that
skill says, then run `lit_search.py` with these arguments:

| Lookup | `--source` | `--query` |
|---|---|---|
| Identity and notices of a DOI at Crossref | `crossref` | `<doi>` |
| Identity and retraction flag at OpenAlex | `openalex` | `openalex_get_work: <doi>` |
| Identity of a preprint | `arxiv` | `<id>` |

These commands are the 1 exception to the rule on addresses and keys. When the
environment has `CROSSREF_MAILTO`, `CROSSREF_API_KEY` or `OPENALEX_API_KEY`, they send
the value to that service on their own. `NCBI_EMAIL` and `NCBI_API_KEY` go only to
NCBI, which these 3 lookups do not use. The operator set these variables for this
tool, so no extra yes is necessary. When the caller forbids it, start the command
with `env -u CROSSREF_MAILTO -u CROSSREF_API_KEY -u OPENALEX_API_KEY`. Never print a
value.

Start the runs for 1 index one after another. Do not add `--fallback`: here each
index must answer for itself. The commands do not send the Crossref filter
`updates:<doi>` and have no exact DOI lookup at Semantic Scholar. For these 2,
open the addresses below with a page reader. Do the same when a title or a year
differs, because the commands leave out `subtitle`, `relation` and the other
dates. Without a shell, open all of the addresses that way.

Index services change their limits and fields. If a response or its headers
disagree with this page, follow the service. If a field named here is absent
from a record, report that you could not read it. Do not read absence as a
clean result. The one exception is `updated-by`, explained under Crossref.

## Prepare the identifier

- DOI: remove a leading `https://doi.org/` or `doi:`. Percent-encode unusual
  characters such as `<`, `>`, `#`, `?` and spaces.
- arXiv ID: `2101.00001` or the older `hep-th/9901001`. A suffix such as `v2`
  selects one version.
- A DOI that starts with `10.48550/arXiv.` belongs to arXiv and is registered
  with DataCite. Expect no Crossref record. Use arXiv for identity, and still
  record Crossref as having no record in the notice check.

## Which index for what

| Paper has | First identity index | Second identity index | Notice check |
|---|---|---|---|
| DOI only | Crossref | OpenAlex or Semantic Scholar | Crossref and OpenAlex |
| arXiv ID only | arXiv | Semantic Scholar or OpenAlex | No DOI to query: report as not done, but report a withdrawal shown by arXiv |
| Both | Crossref for the journal version, arXiv for the preprint | OpenAlex or Semantic Scholar | Crossref and OpenAlex |

Choose the second index before you start. OpenAlex is the usual choice for a
DOI, because one record serves both checks. If the chosen index has no record,
you may ask the other one. Do not change index because of a rate limit.

## Crossref

- One work: `https://api.crossref.org/works/<doi>`
- Notices that point at a work:
  `https://api.crossref.org/works?filter=updates:<doi>`

The record is under `message`.

| Need | Field |
|---|---|
| Title | `title` (a list), and `subtitle` |
| First author | the `author` item with `sequence` set to `first`, then `family` |
| Year | `issued.date-parts`; compare `published-print` and `published-online` if it differs by 1 |
| Preprint or journal version | `type` (`posted-content` is usually a preprint), and `relation` (`is-preprint-of`, `has-preprint`) |
| Notices about this work | `updated-by`: each item has a `type` and the `DOI` of the notice |

`update-to` has the opposite direction. It appears on the notice and names the
work that the notice changes. If the cited DOI has `update-to`, the draft may
cite a notice instead of the paper.

Use both `updated-by` and the `updates` filter, since either can be empty when
the other is not. Crossref leaves `updated-by` out when it holds no notice. If
the work's record loads, that field is missing and the filter list is empty,
write `no notice returned`. This counts as an answer from Crossref, with the
gaps that any index has. Read the `type` of each item. Ignore letter case, and
read a hyphen as an underscore:

- `retraction`, `withdrawal`, `removal`: treat as retracted.
- `partial_retraction`: open the notice. If it covers the cited result, treat
  the paper as retracted for that claim. Otherwise treat it as a correction.
- `correction`, `corrigendum`, `erratum`, `expression_of_concern`: keep the
  paper, with a remark and a link.
- Any other type, such as `new_version`: open the notice and describe it.

A title that starts with `RETRACTED:` or `WITHDRAWN:` is also a sign. Open the
publisher's page to confirm it.

Pace: one request at a time. Without a contact address, Crossref allows 5
requests per second for one work and 1 per second for a list, such as the
`updates` filter. Responses can carry `x-rate-limit-limit` and
`x-rate-limit-interval`. Go slower if they say so.

## OpenAlex

- By DOI: `https://api.openalex.org/works/doi:<doi>`

| Need | Field |
|---|---|
| Title | `display_name` |
| First author | the `authorships` item with `author_position` set to `first`, then `author.display_name` |
| Year | `publication_year` |
| Versions | `type` and `locations` |
| Retraction | `is_retracted` |

`is_retracted: true` is a sign of retraction. Find the notice through Crossref
or the publisher and link it. `is_retracted: false` means only that OpenAlex
holds no flag. The field does not cover errata or expressions of concern, so
report OpenAlex as silent on those unless the record's title or type shows one.

If Crossref and OpenAlex disagree, report both answers and open the publisher's
page if the limits permit. Until that settles it, do not let the paper be the
only support for a claim.

Pace: at most one request per second. No key is needed. Without one, all
requests of your network share a daily budget of 0.10 US dollars. A lookup by
DOI costs nothing, but the service can still answer 429 when it is busy. If it
refuses a request, record OpenAlex as unchecked. Do not look for a key.

## arXiv

- By ID: `https://export.arxiv.org/api/query?id_list=<id>`

The answer is an Atom feed. Read `title`, the first `author/name`, and the year
of `published`, which is the date of version 1. `updated` is the date of the
returned version. `arxiv:doi` and `arxiv:journal_ref`, if present, point to the
published version. A withdrawn preprint normally says so in `arxiv:comment` or
in the abstract.

A feed with no entry, or with an entry titled `Error`, means that arXiv did not
return the paper.

Pace: one request at a time, with at least 3 seconds between requests.

## Semantic Scholar

- By DOI:
  `https://api.semanticscholar.org/graph/v1/paper/DOI:<doi>?fields=title,year,authors,externalIds,venue`
- By arXiv ID: replace `DOI:<doi>` with `ARXIV:<id>`, without the version.

Read `title`, the first item of `authors`, `year` and `externalIds`. One record
can combine the preprint and the journal version. Compare `venue` and
`externalIds` to tell which one the title and year describe.

Use it for identity only. Pace: at most one request per second. Requests
without a key share a common allowance, so a 429 is frequent.

## Compare the fields

- Title: ignore case, punctuation, markup and a missing subtitle. Different
  subject words are a mismatch, unless the record is another version of the
  same work.
- First author: compare family names. Allow for accents, transliteration and
  name order. A different person is a mismatch.
- Year: a gap of 1 can come from online and print dates. Report it as a minor
  difference and give both years.

## Responses that are not answers

| Response | Record as |
|---|---|
| 404, or an empty result when you ask for the work itself | `no record` |
| 429, or a rate message | Wait for the time in `Retry-After`, or 30 seconds without it. Retry at most twice, then `not done: rate limit` |
| 401 or 403 | `not done: access refused` |
| 5xx or timeout | Retry once, then `not done: index error` |
| Outside the caller's limits | `skipped: caller limit`, and send nothing |
