- `ui-prop-tester` ends a run soon after `--actions-max` when an `always` has
  a time limit. Before, a page that kept changing could hold the run open
  until that limit.
- `herdr-docs-sync` removes old pages only from the top of its output folder
  and from `tui/`, `core/` and `app/`. Before, it also removed the Markdown
  files in your other folders there.
- `herdr-docs-sync` skips a symbolic link in a source repository. Before, it
  wrote the path of the link target as the text of the page.
