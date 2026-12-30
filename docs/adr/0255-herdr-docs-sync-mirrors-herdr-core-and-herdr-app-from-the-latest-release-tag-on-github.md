# herdr-docs-sync mirrors herdr-core and herdr-app from the latest release tag on GitHub

horch drives 2 pane hosts: the `herdr` TUI server, and `herdr-core` (`hc`)
with the Herdr desktop app (`herdr-app`). herdr.dev documents only the TUI,
under `/tui/docs/`. The docs of `herdr-core` and `herdr-app` are Markdown
files in their GitHub repositories. So `crates/herdr-docs-sync` reads 3
sources and writes 1 folder for each: `herdr-docs/tui/`, `herdr-docs/core/`
and `herdr-docs/app/`.

For a repository it takes the release tag with the highest version, not the
default branch. The default branch describes commands that `hc update` has
not delivered yet, and a worker that checks a command against the mirror
must read what the installed binary does.

## Consequences

- `repo::latest_tag` compares the 3 numbers of a `v1.2.3` tag. The tag list
  of GitHub is ordered by name, where `v0.1.9` sorts above `v0.1.23`.
- The file list comes from 1 recursive tree request for the tag, so a new
  file in `docs/` is mirrored without a change to the tool. A tree that
  GitHub marks `truncated` stops the run: the prune step needs a complete
  list ([ADR 0163](0163-herdr-docs-sync-lists-pages-from-the-sitemap-prunes-only-from-a-complete-run-and-simplifies-the-markup-first.md)).
- `repo::is_doc` picks `README.md`, `CHANGELOG.md`, the `.md` files of
  `docs/` and `schema/`, and each `SKILL.md`. It skips every agent
  instruction file (`AGENTS.md`, `CLAUDE.md`, `GEMINI.md` and their variants,
  in any letter case): a harness reads a file of that name as orders, and
  the text comes from another project.
  It skips the OpenRPC documents: `hc schema` prints the one that matches
  the installed binary.
- A repository file is written unchanged, under its own path, so its
  relative links keep working inside `herdr-docs/core/` and
  `herdr-docs/app/`.
- `herdr-docs/README.md` is written by the tool and names the tag of each
  repository. It is the answer to "which version does the mirror describe".
- The prune removes files only at the top level of `herdr-docs/` and under
  `tui/`, `core/` and `app/`, and compares whole relative paths. It reads the type of an entry without following a
  symbolic link, so a link in the folder cannot lead it to a file outside. The first run after this change removed the pages that the
  old layout kept at the top level.
- The requests carry no token. GitHub allows 60 API requests an hour
  without a login, and a run makes 4.
