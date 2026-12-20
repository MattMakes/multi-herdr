# Classic search work

Open this file only on a request for SEO help. Stay inside what Google and Bing
permit. Turn down bought links, bot-only content, invisible copy and term padding.

## Technical audit outline

| Area | Checks |
| --- | --- |
| Crawl | `robots.txt` rules, `sitemap.xml` present and listed in `robots.txt`, no important page blocked |
| Index | Canonical tags, `noindex` only where meant, no duplicate URLs (http and https, www and bare, trailing slash) |
| Status | No broken internal links, redirects in one hop, real 404 status for missing pages |
| Speed | Page weight, image sizes, render-blocking files |
| Mobile | Viewport tag, readable text, tap targets |
| Language | `lang` attribute, `hreflang` links (below) |

## Keyword overlap check (before any title, heading or description change)

Two or more pages that target one query compete with each other. Check this
first.

With search analytics access (granted or supplied by the user):

1. Export page and query data.
2. Find queries where 2 or more pages get impressions.
3. Keep a query as overlap only when the pages serve the same intent in the
   same locale, and the data shows harm: the pages alternate in rank for the
   query over the period. Pages with distinct intents or locales are not
   overlap.

Without analytics access:

1. Take the page list from `sitemap.xml`.
2. Compare each page title and `h1`. Group pages that start with the same
   main phrase.
3. Note in the report that the result rests on no click figures.

Then:

- Give each query one owner page.
- Propose new titles, headings and descriptions so that no 2 pages lead with
  the same main keyword. Give the other pages a distinct, more specific
  (long-tail) phrase.

Overlap report:

| Query or phrase | Pages | Owner page | Proposed change for the other pages |
| --- | --- | --- | --- |
| pruning shears guide | /guides/pruning-shears, /blog/choosing-shears | /guides/pruning-shears | Title of /blog/choosing-shears: "Bypass vs anvil pruning shears for small gardens" |

## Keyword cluster plan

| Cluster | Owner page | Supporting pages | Main query | Related queries |
| --- | --- | --- | --- | --- |

## On-page checklist

- [ ] One `h1` that matches the page topic
- [ ] Title unique across the site, main phrase near the start
- [ ] Meta description unique, written for the reader
- [ ] Descriptive URL
- [ ] Internal links with descriptive anchor text
- [ ] `alt` text on meaningful images
- [ ] Canonical tag points to the preferred URL
- [ ] Structured data where the page kind matches

## Mixed languages

If one page mixes 2 languages without language tags:

1. Set the `lang` attribute on the `<html>` element to the main language.
2. Mark each span in another language with its own `lang` attribute.

If the site has separate localized versions of a page:

1. Set the `lang` attribute on the `<html>` element of each version.
2. Add `hreflang` alternate links on every version that point to every
   version, itself included, so the set is complete and reciprocal.
3. Add an `x-default` entry for the fallback version.

```html
<link href="https://example.com/en/page" rel="alternate" hreflang="en">
<link rel="alternate" hreflang="es" href="https://example.com/es/page">
<link href="https://example.com/" rel="alternate" hreflang="x-default">
```
