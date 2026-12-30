# herdr-docs-sync

## Purpose

Mirrors the Herdr documentation as local Markdown in `herdr-docs/`: the TUI pages of herdr.dev in `tui/`, and the docs of the latest release of `herdr-core` and `herdr-app` in `core/` and `app/`.

## Ownership

- `src/sitemap.rs`: the TUI page list, from the site's `sitemap.xml`
- `src/html.rs`: the strict parser of the site pages, and the scanner that `src/sitemap.rs` shares. An unclosed or unexpected tag and an unknown entity fail the page
- `src/clean.rs`: reducing a parsed page to its content. `src/page.rs`: rendering that content as Markdown
- `src/repo.rs`: the repositories (`REPOS`), the latest release tag of each and the files to mirror from it
- `src/main.rs`: the flags (`--out`, default `herdr-docs`), the index `herdr-docs/README.md` and the prune
- The output folder `herdr-docs/` at the repository root
- Fetching is `net.rs` of `crates/herdr-install`, compiled here with `#[path]`. It runs the system `curl`

## Local Contracts

- The TUI page list comes from the sitemap, not from a crawl of links ([ADR 0163](../../docs/adr/0163-herdr-docs-sync-lists-pages-from-the-sitemap-prunes-only-from-a-complete-run-and-simplifies-the-markup-first.md))
- The `herdr-core` and `herdr-app` docs come from GitHub, at the release tag with the highest version, and are written as they are ([ADR 0255](../../docs/adr/0255-herdr-docs-sync-mirrors-herdr-core-and-herdr-app-from-the-latest-release-tag-on-github.md))
- From a repository it takes `README.md`, `CHANGELOG.md`, the `.md` files of `docs/` and `schema/`, and each `SKILL.md`. It never mirrors a repository file whose name, in any letter case, is an agent instruction file (`INSTRUCTION_FILES` in `src/repo.rs`), or a symbolic link
- A file name is the path under `herdr-docs/`: `tui/install.md`, `core/docs/commands.md`
- Pruning deletes every `.md` file at the top level of `herdr-docs/` and under `tui/`, `core/` and `app/` that no source lists. It leaves every other folder. It runs only after a complete run, and it never follows a symbolic link
- It sends no token to GitHub. A run makes 4 requests to the GitHub API, which allows 60 an hour without a login
- Starlight markup is re-serialised before it is converted ([ADR 0163](../../docs/adr/0163-herdr-docs-sync-lists-pages-from-the-sitemap-prunes-only-from-a-complete-run-and-simplifies-the-markup-first.md))
- `herdr-docs/` is output. A hand edit there is lost on the next sync
- It does not depend on `horch-core`

## Work Guidance

## Verification

- `cargo test -p herdr-docs-sync`
- `just herdr-docs --dry-run`: reads the live sources and writes nothing

## Child KEYS Index

- None
