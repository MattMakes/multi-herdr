# Application graph of a JavaScript or TypeScript app

## Design

`recreate app-graph --task C [--json]` reads the acquired tree and the
stored web captures of the task. It runs no code of the app and uses no
network. It writes `C/app-graph.json` (schema `app-graph`) with its record in
A. The record stays on C: it holds paths, names and channel strings of the
outside app, so no part of it crosses the wall.

Inputs, each read through `authority.check` with `retry=False`:

- `C/task.json`, `C/inventory.json`.
- Each file of the inventory under `C/quarantine/src/` with the role
  `source`, `test` or `config`: the JavaScript and TypeScript modules
  (`.js .jsx .mjs .cjs .ts .tsx .mts .cts`), each `package.json`,
  `tsconfig*.json`, `jsconfig.json`, `binding.gyp` and `.html` file. A file
  whose bytes differ from its inventory digest refuses the run.
- Each `C/runs/w-*/capture.json`, with the script bodies and the source-map
  originals that it names. A body whose digest differs refuses the run.

The record holds:

- `nodes`: `module`, `package`, `entry`, `chunk`, `process`, `ipc-channel`
  and `native-binding`, each with an `id`.
- `edges`: `from`, `to`, `kind` and `evidence` (file and line, or line null
  for a whole file).
- `unresolved`: each import that does not resolve, with its file, line,
  specifier and class: `package`, `missing-local` or `dynamic`.
- `coverage`: counts of modules, read and unread files, imports, resolved
  imports by resolution rule, unresolved imports by class, captures, chunks
  and originals that map to no tree file.
- `unknowns`: each fact that the command cannot determine, with a kind, a
  path and a reason.
- `sources`: the source selection: the tree, each config file that it used,
  each workspace package and each capture.

Exit 0 written, 1 internal error (the record fails its schema), 2 refused.

Limits: 4 MiB for each module, 1 MiB for each config and HTML file,
20000 modules, 8 levels of `extends` in a `tsconfig`, 64 levels of JSON
depth (`app_scan.require_shallow`), 64 MiB for each `capture.json`.

Not done: see the list at the end of this file.
