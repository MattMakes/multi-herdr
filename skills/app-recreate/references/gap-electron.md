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
| 1 script or page | 4 MiB | the file is in `scanned.unread` |
| Scanned text of 1 app | 64 MiB | the rest is in `scanned.unread` |
| Searched binary | 1 GiB | the file is in `fuses` unread |
| Fuse wires in 1 file | 16 | an unknown |

A file whose inventory entry has no digest (it was over the read cap of
`acquire`) is not read. It is an unknown, never a guess.

Not done: passive inspection of a running app, an owned launch, scenario
actions, code of `node_modules/`, IPC channel names that are not string
literals, and asar integrity hashes.
