# Readability and structured data

## Script-free rendering

Many AI crawlers do not run JavaScript. For each key page:

1. Fetch the raw HTML without running scripts.
2. Check that the main content (headings, body text, prices, answers) is in
   that HTML. Content that appears only after scripts run counts as missing
   for those crawlers.
3. Fix target: server-side rendering, static generation, or a plain HTML
   fallback for the main content.

## Heading outline

- Exactly one `h1`.
- Levels go down without gaps (`h1`, then `h2`, then `h3`). No level is used
  only for its font size.
- Each heading describes the section under it.
- Fix target: the heading element to change, by its text.

## Availability tiers

Give each page one tier. Tier 1 is the easiest for a model to use.

| Tier | Form of the main content |
| --- | --- |
| 1 | A Markdown version exists (for example the page URL with `.md`, or a link from `llms.txt`) |
| 2 | Semantic HTML in the raw response: real headings, paragraphs, lists, tables |
| 3 | In the raw HTML, but in generic containers with weak structure |
| 4 | Only present after scripts run |
| 5 | Only inside images, PDFs or other documents, with no text version |

A page in tier 4 or 5 gets a fix item in phase 1 or phase 2 of the plan.

## Structured data

Check JSON-LD (or microdata) on the pages where it applies:

| Page kind | schema.org type |
| --- | --- |
| Fixed questions and answers written by the site | `FAQPage` |
| 1 question with answers from users | `QAPage` |
| Step guide | `HowTo` |
| Article or blog post | `Article` |
| Product | `Product` |

The type describes the page for any reader. Search rich results are a
separate matter: before you name one, check that the search engine still
supports it for this type and kind of site. Do not promise a rich result
for a type the engine has limited or dropped.

For each type, report:

| Type | Status | Eligible pages | Pages with it | Fix target |
| --- | --- | --- | --- | --- |
| `FAQPage` | present / missing / invalid | 12 | 3 | The 9 FAQ pages without it |

`invalid` means the block does not parse, misses required properties, or
says something the visible page does not show. schema.org is a published
vocabulary. How much a given AI system uses it is not public, so do not
promise a ranking or citation effect.
