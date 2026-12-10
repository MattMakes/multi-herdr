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

## Use

The controller runs `recreate app-graph --task C` after `acquire`, and again
after each `web` command that adds a capture. It does not need GATE 1 and it
does not change `C/graph.json` or `C/capabilities.json`. stdout is a summary
with the record path and the coverage counts. `--json` prints the whole
record. stderr has 1 line, for example:

```
recreate app-graph: 16 modules, 53 edges, 2 unresolved (1 package, 1 local, 0 dynamic), 2 unknowns
```

The analyst and the auditor read `C/app-graph.json` on C. A role that writes
D or K never copies a path, a name or a channel string of the record.

## Rules

- Module: an inventory file with a JavaScript or TypeScript suffix and a role
  other than `vendor`. A file of role `vendor` (`node_modules`) is not read.
- Import: `import ... from "x"`, `import "x"`, `export * from "x"`,
  `export {a} from "x"`, `require("x")`: kind `import`. `import("x")`: kind
  `dynamic-import`. A template with no `${}` counts as a literal. A form whose
  argument is not a literal is unresolved with class `dynamic`. Text in a
  comment, a string, a template or a regular expression is not an import.
- Resolution order of a relative specifier: the exact file, then the
  TypeScript file for a JavaScript suffix (`./a.js` names `a.ts`, `a.tsx` or
  `a.d.ts`, `.mjs` names `.mts`, `.cjs` names `.cts`), then each module
  suffix, then `index` with each suffix. A query (`?raw`) is removed first.
- Resolution order of a bare specifier in the tree: `paths` of the nearest
  `tsconfig.json` or `jsconfig.json` (with its `extends` chain, longest
  prefix wins), then `baseUrl`, then a workspace package (each
  `package.json` with a `name`: its `exports`, else `types`, `module`,
  `main`, then `index`), else a package. A `node:` name or a Node built-in
  name is a package with `builtin` true. A `paths` or workspace rule that
  matches but names no module gives `missing-local`.
- A specifier that starts with `/` or `#` gives `missing-local`.
- A `.node` specifier, `require("bindings")("x")` and each `target_name` of
  a `binding.gyp` give a `native-binding` node. `process.dlopen` is an
  unknown.
- Process signals: `ipcMain` or `new BrowserWindow` is `main`,
  `contextBridge` is `preload` (it wins over `ipcRenderer` in the same file),
  `ipcRenderer` is `renderer`, an HTML `<script src>` target is `renderer`,
  the literal target of `new Worker`, `new SharedWorker`,
  `serviceWorker.register` or `fork` is `worker`, and the literal `preload:`
  path is `preload`. A process spreads along static and dynamic import edges.
  Example: `main.ts` has `ipcMain`, and imports `store.ts`, so both run in
  `main`. Counterexample: a module that no signal reaches gets no process and
  is counted in `modules_without_process`.
- IPC: `ipcMain.handle|handleOnce|on|once` is `ipc-handle`,
  `ipcRenderer.invoke|send|sendSync` and `webContents.send` are `ipc-send`,
  `ipcRenderer.on|once` is `ipc-listen`. The channel must be a literal, else
  the call is an unknown.
- Entry: `main`, `module`, `browser`, `bin` and each `exports` key without
  `*` of each `package.json`, and each `<script src>` of an HTML page. A
  target that is not a module in the tree is an unknown.
- Capture: each script row is a `chunk`. Each source-map original maps to
  the 1 tree module whose path equals its name or ends it (the name loses its
  scheme and the part before `/./`). An original that fits more than 1 file is
  an unknown. An original that fits none is a module with the capture id as
  its origin. Its relative imports resolve among the originals of the same
  capture.

## Limits

- The lexer does not know JSX text. A quote in JSX text starts a string that
  ends at the end of the line, so an import on the same line is lost.
- An expression inside `${}` of a template is not read.
- A served path (`/assets/app.js`) that differs from the tree path is an
  unknown entry: the build mapping is not read.
- The file evidence of a `package.json` field is the line of its first key
  match.

## Not done

- Routes and HTTP endpoints: the gap row G-03 asks for packages, modules,
  chunks, processes, IPC and native bindings. Routes need router rules of
  each framework, which this command does not have.
- Use of `tokenizer.py`: its public `scan` gives no line numbers, and each
  edge needs a line. The command has its own small lexer. `tokenizer.py`
  does not change.
- Bundle chunks from the source tree (bundler config, `import()` split
  points as chunks): the bundler config is code, and the command runs no code.
  A dynamic import is an edge of kind `dynamic-import`.
- Chunk-to-chunk load edges of a capture: the stored script bodies are only
  checked against their digest. Their module tables are not linked.
- Package archives (`.tgz`, `.asar`): `acquire` unpacks the tree; an archive
  inside the tree is not opened.
- A `tsconfig` `extends` that names a package: the package is not in the
  tree, so its options are an unknown.
- `package.json` `imports` (`#name`): the class is `missing-local`.
- Capability edges and waves: `recreate graph` owns them. This record does
  not change the capability list.
