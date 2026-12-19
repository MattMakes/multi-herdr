# Summary files for language models

`llms.txt` is a community convention, proposed at llmstxt.org in September
2024. As of 2026-06, no standards body has adopted it. It sits in the root
folder as Markdown, gives an overview of the site, and points to the pages
that matter. `llms-full.txt` is an extra, optional file with the longer text
of those pages in one document. As of 2026-06, adoption by AI systems is
uneven and not proven: say so plainly in the report. The files are cheap to
publish, so the usual advice is to publish them, without a promise of results.

## Status check

Record one status per file:

| Status | Rule |
| --- | --- |
| present | The file loads with status 200 and is Markdown |
| missing | Status 404, or an HTML error page served with status 200 |
| stale | It links pages that now fail, or the linked pages changed much later than the file (compare the sitemap `lastmod` dates with the file date) |
| unknown | The fetch failed for another reason. Record the status |

For a stale file, list each broken or outdated link as a fix target.

## Draft layout

Draft from the pages that the user names. Use only facts from those pages.

```markdown
# <Site name>

> <One sentence that says what the site or business offers and for whom.>

## Main pages

- [<Page title>](<url>): <one line on what the page answers>
- [<Page title>](<url>): <one line>

## <Topic name>

- [<Page title>](<url>): <one line> (~<N> tokens)

## Optional

- [<Page title>](<url>): <one line> (~<N> tokens)
```

Rules for the draft:

- The top heading is the site or business name.
- The blurb is one quoted line.
- Each main link has a short note.
- Each link in a topic section also shows a rough token count. Use the method
  of `token-budget.md`.
- The `Optional` section holds pages a model can skip when space is short.

Example: an equipment hire business lists 4 pages (rates, hire conditions, where
it delivers, how to reach it). Its `Main pages` section holds those 4 links, each
with its note.

## Related proposals

Other machine-readable files for agents (capability lists, permission
manifests and similar) are emerging proposals as of 2026-06. Mention them only as
optional and unproven. Do not score a site down for not having them.
