# Trace 1 literal seed through the application graph

## Design

`recreate trace --task C --kind K --seed TEXT [--direction D] [--depth N]
[--max-nodes N] [--page N] [--page-size N] [--edits] [--json]` walks the
application graph (`C/app-graph.json`, from `recreate app-graph`) from the
nodes that 1 literal seed names. It runs no code of the app and uses no
network.

Seed kinds (`--kind`), each an exact match:

- `module`: a module node whose path or id is the seed, or a package node
  whose name is the seed.
- `channel`: the IPC channel node whose name is the seed.
- `route`: each row of `C/routes.json` whose `pattern` is the seed.
- `api`: each endpoint of `C/endpoints.json` whose `template` is the seed.
- `string`: each tree module whose text holds the seed. The text is read
  from `C/quarantine/src/` and must have the SHA-256 of `C/inventory.json`.

A route row or an API site of origin `tree` names the module of its file. One
of origin `script` names the chunk with the same stored path. A site that
names no node is an unknown.

Inputs, each read through `authority.check` with `retry=False`, each passed
through `app_scan.require_shallow` and its schema: `C/app-graph.json` always;
`C/routes.json`, `C/endpoints.json` or `C/inventory.json` for their seed kind;
`C/capabilities.json` with `--edits`.

Walk: `outgoing` follows each edge from `from` to `to`, `incoming` from `to`
to `from`, `both` is the union of the 2 walks. Each IPC channel gets a
derived edge (`ipc-served-by`) to each module with an `ipc-handle` or
`ipc-listen` edge to it, so a sender reaches the code that serves it.

Records, both on C, both recorded in A with `authority.record`:

- `C/trace.json` (schema `trace`): `inputs` (SHA-256 of each input), `seed`,
  `direction`, `limits`, `summary`, `nodes` (with the hops of each
  direction), `edges` (each edge that the walk followed, with its evidence),
  `paths` (1 shortest path from a seed node to each reached node), `files`
  (the tree module paths), `unknowns` and `edits`.
- `C/trace-edits.json` (schema `capability-edits`), only with `--edits` and
  only when 1 or more split edits exist. Each run deletes an earlier one.

stdout: a summary, or with `--json` 1 page of `paths`, `nodes` and `edges`.

Exit codes: 0 written. 1 internal error (a record fails its schema; nothing
is written). 2 refused: a missing, changed or damaged input, a seed that
names no node, a bad option, a page after the last page.

Limits: a seed is 1 to 512 characters with no line break. `--depth` 1 to 64
(default 16). `--max-nodes` 1 to 50000 (default 5000): the walk stops there,
`summary.truncated` is true and an unknown says so. `--page-size` 1 to 1000
(default 100). 64 MiB for each JSON input, 4 MiB for each module text.

Locks: `state.transition(t)` from the first read to the last write. It writes
nothing to D or K.

Not done: see the list at the end of this file.

## Use

The analyst runs `recreate trace` after `recreate app-graph`, before GATE 1,
to find the files of 1 capability. Example: the code that serves the IPC
channel `notes:save`, with the files as a split proposal:

```
recreate trace --task C --kind channel --seed notes:save --direction incoming --edits
recreate curate --task C --edits C/trace-edits.json
```

stderr has 1 line, for example:

```
recreate trace: 1 seed node(s), 4 nodes, 4 edges, 3 paths, 2 files, 1 unknowns, 0 edits
```

`--json --page 2 --page-size 50` prints rows 51 to 100 of `nodes`, `edges`
and `paths`, with `pages` and `totals`. The record always holds every row.

The analyst and the auditor read `C/trace.json` on C. A role that writes D
or K never copies a path, a name or a seed of the record.

## Rules

- Seed match is exact. Example: `--kind module --seed src/a.ts` names
  `module:tree:src/a.ts`. Counterexample: `--seed a.ts` names no node and is
  refused.
- The seed nodes count toward `--max-nodes` and are always in the trace.
- Each walk is breadth-first, in node id order. `hops` is the length of the
  shortest path. A path is kept for each node that is not a seed node.
- An edge is listed when the walk followed it and both of its nodes are in
  the trace, also when its far node was reached before.
- A derived `ipc-served-by` edge goes from a channel to its handler or
  listener. Example: `preload.ts` sends `notes:save`, `main.ts` handles it:
  the outgoing walk from `preload.ts` reaches `main.ts`. The incoming walk
  from a module that `main.ts` imports reaches `preload.ts` the same way.
- `files` holds the path of each reached module of origin `tree`.
- Unknowns: `site` (a route row or an API site whose file has no node),
  `unread` (a module text that the string search did not read, or the files
  that app-graph did not read), `unresolved` (an import of a reached module
  that does not resolve on an outgoing walk; on an incoming walk, the count of
  such imports in the whole graph), `truncated` (the node limit),
  `unplaced` (a trace file that no capability holds, with `--edits`).
- Edits: 1 `split` for each capability that holds some, but not all, of the
  trace files. Its part gets the id `trace-<kind>`, with `-2`, `-3` when the
  id is taken. A capability whose files are all on the trace gets no edit.

## Limits

- A trace is as complete as the graph. A dynamic import, a route that the
  code builds at run time, or an IPC channel that is not a literal is not an
  edge, so the walk does not cross it.
- A string seed searches only tree modules of the graph, not config files,
  captured scripts or source-map originals.
- An incoming walk from a package or a process node reaches each module that
  imports the package or runs in the process: use `--depth`.

## Not done

- Fuzzy, prefix or pattern seeds: an exact match keeps the seed a literal and
  the result reproducible. A route seed with a parameter must use the pattern
  text of `C/routes.json`.
- All simple paths: their count grows exponentially. 1 shortest path for each
  node gives the chain of evidence.
- An undirected walk for `both`: it reaches each module of the same component
  through hub nodes such as a process or a package.
- A route seed joined to its handler module across files: `C/routes.json`
  gives the file of the route row, not the file of its handler function.
- A string seed in captured scripts: their modules have no line table in the
  graph, so the seed node would be the whole chunk.
- Merge edits across capabilities: a split per capability is the narrowest
  change that `recreate curate` accepts. The analyst merges the parts.
- Connection to `recreate next`, `SKILL.md` and the skills catalog: the
  integration task owns those files.
