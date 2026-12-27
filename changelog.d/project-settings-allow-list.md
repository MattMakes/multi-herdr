- A project can no longer start a command in a Claude pane, or send your login
  to another host, with a file that it brings. horch loads the Claude settings
  of a project only when it knows each key in them, and finds no plugin folder
  in `.claude/skills/` and no `hooks` or `mcpServers` in the front matter of a
  project skill, command or agent. If not, the pane loads only your user
  settings, prints 1 line with the file and the reason, and tells the worker to
  read the instruction files of the project, such as `AGENTS.md`.
- Known limit: horch checks these files 1 time, before the worker starts. If a
  merge, a checkout or another program brings such a file into the project while
  the worker runs, Claude still loads it.
