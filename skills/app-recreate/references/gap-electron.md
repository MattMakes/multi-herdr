# Electron reader

`recreate electron --task C [--json]` reads an Electron app in the
quarantine without running it. It is static analysis only.

## Design

Inputs:

- The trusted `C/task.json` and `C/inventory.json`, read with
  `authority.check`. Each file of the quarantine is read only when its bytes
  have the SHA-256 that the inventory holds. A difference refuses the run.
- An archive app: each inventory file whose name ends in `.asar`.
- A folder app: each `package.json` outside `node_modules/` that lists the
  dependency `electron`, or that is at `resources/app/package.json`.
- The fuse wire: every inventory file with a digest is searched for the
  sentinel of the fuse wire.

Record: `C/electron.json` (schema `electron`), recorded in A with
`authority.record`. Fields: `schema_version`, `task_id`, `inventory_sha256`,
`summary`, `apps`, `fuses`, `unknowns`. Each app has `root`, `kind`,
`archive`, `package`, `main_entry`, `preloads`, `pages`, `ipc` and `scanned`.

Exit codes: 0 the record is written, 1 internal error (the record fails its
schema), 2 refused or caller mistake, 3 no Electron app and no fuse wire in
the quarantine (no record is written).

Limits:

| Limit | Value | Result when passed |
| --- | --- | --- |
| Archive size | 256 MiB | archive `unread` |
| Archive header | 16 MiB | archive `over-limit` |
| Archive members | 50000 | archive `over-limit` |
| `package.json` | 1 MiB, JSON depth 64 | package unknown |
| 1 script | 4 MiB | the file is in `scanned.unread` |
| Scanned text of 1 app | 64 MiB | a script that does not fit is in `scanned.unread` |
| Searched binary | 1 GiB | the file is in `fuses.unread` |
| Fuse wires in 1 file | 16 | an unknown |

A file whose inventory entry has no digest (it was over the read cap of
`acquire`) is not read. It is an unknown, never a guess.

## Rules

- Archive format: an 8-byte size record (`4`, then the header size), then
  the header record (its size, the text length, the JSON text), then the
  data. A member offset counts from the end of the header record. A header
  that breaks this layout, a member name that is not 1 plain name, or a
  member outside the data makes the archive `damaged`, and no member is read.
- A member with `unpacked` is listed in `archive.unpacked` and is not read. A
  member with `link` is listed in `archive.links` and is not followed.
- `package.json`: `name`, `version`, `main` and `scripts` are copied.
  Scripts are listed (name and command) and never run.
- Main entry: the declared `main`, tried as written, with `.js`, and with
  `/index.js`. With no `main`, the entry is `index.js` and `declared` is
  false. `found` says if the file is in the app.
- Scripts are the files that end in `.js`, `.cjs`, `.mjs`, `.jsx`, `.ts` or
  `.tsx`, outside `node_modules/`. A small lexer drops comments and reads
  string literals, so a call inside a comment or a string is not a call.
- IPC: the first argument of `ipcMain.<on|once|handle|handleOnce|...>` and
  `webContents.send` (main side), and of
  `ipcRenderer.<send|sendSync|invoke|on|once|postMessage|...>` (renderer
  side). A channel is `paired` when both sides name it. A first argument that
  is not a plain string literal (a variable, an escape, a template with
  `${`) goes to `ipc.dynamic`.
- Preload: the last script-path string literal in the value of a `preload:`
  property. `path` is that literal resolved from the folder of the file, then
  from the app root, or null.
- Pages: the `.html` and `.htm` files of the app, and the string argument of
  each `.loadFile(` and `.loadURL(` call.
- Fuse wire: the sentinel, 1 version byte, 1 length byte, then 1 byte for
  each fuse: `0` disabled, `1` enabled, `r` removed, any other byte
  `unknown`. A version outside 1 to 31, a length of 0 or a cut wire is
  `invalid`. Version 1 names fuses 0 to 7. Another index or version has the
  name null.

## Use

Run it after `acquire`, at any phase. The record is contaminated material on
C. No path, name or text of it crosses to D or K. An analyst uses it to find
the main and renderer sides of a capability and the IPC contract between
them. An auditor uses `fuses` to judge what the packaged app permits.

Example: `recreate electron --task ~/.local/state/app-recreate/contaminated/<task>`
prints a summary such as `"apps": 1, "channels": 12, "paired": 10`. Then
`recreate electron --task C --json` prints the whole record.

For a packaged app, acquire with read and file limits above the archive and
binary sizes (`--max-file-bytes`, `--max-total-bytes`, `--max-read-bytes`),
or the archive and the binary are unknowns.

## Not done

- Passive inspection of a running app: it needs a running process of the
  outside app. No command runs the outside app except `observe-run`.
- An owned launch with scenario actions: the same reason. It needs a plan for
  the observer and the sandbox of `observe-run`.
- Code under `node_modules/`: it is third-party code, not the app.
- Channel names that are not string literals: static reading cannot give the
  value. They are listed in `ipc.dynamic`.
- IPC through an alias of the module (for example `const r = ipcRenderer`)
  or through a bundler rename: the reader matches the names `ipcMain`,
  `ipcRenderer` and `webContents` only.
- Members of `app.asar.unpacked/` and linked members: the archive does not
  hold their bytes.
- The asar integrity hashes: they need the key of the signer and do not
  change what the app does.
- Fuse names of a schema version above 1: the reader knows only version 1.
