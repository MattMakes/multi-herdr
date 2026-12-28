# herdr-docs-sync

## Purpose

Mirrors the Herdr documentation of herdr.dev as local Markdown in `herdr-docs/`. It finds the pages in the sitemap, converts each to Markdown and writes it to the output folder.

## Ownership

- `src/sitemap.rs`: the page list, from the site's `sitemap.xml`
- `src/page.rs`, `src/clean.rs`: fetching a page and converting its markup to Markdown
- `src/main.rs`: the flags (`--out`, default `herdr-docs`) and the prune
- The output folder `herdr-docs/` at the repository root

## Local Contracts

- The page list comes from the sitemap, not from a crawl of links ([ADR 0163](../../docs/adr/0163-herdr-docs-sync-lists-pages-from-the-sitemap-prunes-only-from-a-complete-run-and-simplifies-the-markup-first.md))
- Pruning deletes local files that the site no longer lists. It runs only after a complete run
- Starlight markup is re-serialised before it is converted ([ADR 0163](../../docs/adr/0163-herdr-docs-sync-lists-pages-from-the-sitemap-prunes-only-from-a-complete-run-and-simplifies-the-markup-first.md))
- `herdr-docs/` is output. A hand edit there is lost on the next sync
- It does not depend on `horch-core`

## Work Guidance

## Verification

- `cargo test -p herdr-docs-sync`

## Child KEYS Index

- None
