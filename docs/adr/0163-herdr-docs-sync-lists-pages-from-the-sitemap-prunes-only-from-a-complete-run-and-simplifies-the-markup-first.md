# herdr-docs-sync lists pages from the sitemap, prunes only from a complete run and simplifies the markup first

`crates/herdr-docs-sync` discovers the TUI documentation pages from herdr.dev's
`sitemap.xml` (`crates/herdr-docs-sync/src/sitemap.rs`) instead of crawling
links. The sitemap is the authoritative page list. Pages appear and
disappear between releases, and a crawl would also have to decide what
counts as documentation. Because pages disappear, the sync prunes local
files that no source lists any more, and pruning deletes local
documentation. So it acts only on a complete and trustworthy picture of
every source. The `herdr-core` and `herdr-app` docs come from GitHub
([ADR 0255](0255-herdr-docs-sync-mirrors-herdr-core-and-herdr-app-from-the-latest-release-tag-on-github.md)).

The docs site is Astro Starlight with Expressive Code, which wraps content
in presentation markup that a generic HTML-to-markdown pass turns into
noise. `crates/herdr-docs-sync/src/clean.rs` therefore reduces the page to a
small content tree first, and `page.rs` renders that tree as markdown.

The parser in `html.rs` is our own and reads only the well-formed markup that
the site serves. It is not a general HTML parser. A page with an unclosed or
unexpected tag fails, so a layout change shows as an error and not as a
damaged page.

## Consequences

- `sitemap::parse` counts only `<loc>` element text. Each entry also carries
  `xhtml:link href="..."` alternates for the translated sites. Scanning
  attributes pulls in every `/ja/` and `/zh-cn/` page plus malformed
  fragments such as `https://herdr.dev/docs/"/>`.
- `prune_stale` runs only when every page was fetched and converted in this
  run. If any page failed, the run does not know what the site really
  contains, and deleting on that basis could destroy good docs.
- `SitemapScan::finish` rejects XML that ends with elements still open. A
  truncated download parses as valid-so-far XML and yields a short page
  list, which the prune step would act on by deleting good local files.
- The page `<h1>` sits in a sibling panel, outside `.sl-markdown-content`.
  A naive extraction loses every page title.
- Each heading carries an anchor link with an icon and screen-reader text,
  which would otherwise appear as stray link text after every heading.
- A code block is not `<pre><code>` with a language class. The code is
  split into 1 element per line and 1 `<span>` per token. Converting that
  directly loses the language, gains a blank line per token, and picks up
  the "Terminal window" caption and the copy-to-clipboard button.
- `clean.rs` renders a table to markdown itself, and the content tree holds
  the finished text, so no markdown escaping can alter it.
