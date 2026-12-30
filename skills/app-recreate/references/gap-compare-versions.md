# Compare 2 versions of an outside app

## Design

`recreate compare-versions --task NEW --old OLD [--max-read-bytes N] [--json]`

Inputs: 2 acquired tasks of 2 revisions of 1 outside app. `NEW` and `OLD` are
the contaminated folders that `acquire` printed. They can be in 2 state bases.

The command reads only trusted records, each through `authority.check`
(`retry=False`), and parses each JSON input with `app_scan.require_shallow`:

| Section | Input in each task | Compared by |
| --- | --- | --- |
| `inventory` | `C/inventory.json` | file path and SHA-256 |
| `graph` | `C/graph.json` | file import edges of paths that both graphs read |
| `web` | every `C/runs/<capture-id>/capture.json` | routes and HTTP exchanges (method, path, status) |
| `records` | every other recorded `C/<name>.json` | the JSON value without volatile keys |

The record is `NEW/compare-versions.json` (schema `compare-versions`), written
with `authority.record`. A new run replaces it. It holds `task_id`,
`old_task_id`, `created`, 1 object for each section, and `summary`.

Rules:

1. Data that is missing in 1 version is `unknown`, never `unchanged`.
2. A section with no input in 1 or both tasks has `status` `unknown` and a
   `reason`. A section with input in both has `status` `compared`.
3. Inventory: a path in both with 2 digests is `changed`, with 1 digest is
   `unchanged`. A path with a null digest on a side, or in `unread`,
   `skipped` or a submodule of a side, is `unknown`. A path in 1 side only is
   `added` or `removed` only when the other side has complete coverage; else
   it is `unknown`.
4. Graph: an edge is compared only when its source file is a node of both
   graphs and is not `unread` in either. Other sources are `unknown`.
5. Web: captures have random ids, so the command compares the union of the
   evidence of each version. Evidence in 1 version only is `only_new` or
   `only_old`, not `added` or `removed`: the 2 captures can follow other
   steps. A capture with coverage unknowns makes `complete` false.
6. Records: the keys `task_id`, `capture_id`, `created`, `recorded` and
   `capability_list_sha256` are removed at every depth before the compare. A
   record in 1 task only is `unknown`.
7. An input over `--max-read-bytes` (default 64 MiB) makes its section
   `unknown` with the reason. It is not a refusal.

Refusals, exit 2, and no record is written:

- `NEW` and `OLD` are the same task, or a folder is not a task;
- a file with no authority record, a record with no file, a file that changed
  after its record, an interrupted record;
- a trusted input that is not valid JSON, is not an object, or nests too deep.

Exit 0 written, 1 internal error (the record fails its schema), 2 refused.

Locks: the command holds `state.transition` of `NEW` only. It reads `OLD`
without its lock, so 2 runs in the 2 directions cannot deadlock. Each read of
`OLD` is still checked against its digest.

Not done (see the end of this file): code behavior, capability matching,
runtime runs of `observe-run`, and DOM, console and storage evidence.

## Use

1. Acquire each revision as its own task: `recreate acquire '<source>' --ref
   '<old ref>'`, then `recreate acquire '<source>' --ref '<new ref>'`.
2. Run `graph` in both tasks to compare import edges. Run `web capture` in
   both tasks to compare web evidence. A section without input in both tasks
   is `unknown`.
3. Run `recreate compare-versions --task <new C> --old <old C>`.
4. Read `<new C>/compare-versions.json`. Each entry of `unknown` is a gap of
   the evidence, not a sign that nothing changed.

Example: the old revision has `shop/price.py`, the new one has `shop/tax.py`,
and `shop/main.py` imports `shop/tax.py`. Both inventories are complete and
both tasks have a graph. stdout:

    {
      "artifact": "<new C>/compare-versions.json",
      "edges_added": 1,
      "files_added": 1,
      "files_removed": 1,
      ...
    }

The record lists `shop/tax.py` in `inventory.added`, `shop/price.py` in
`inventory.removed`, and the edge `shop/main.py` to `shop/tax.py` in
`graph.edges_added`. `shop/tax.py` is in `graph.unknown`: it is a node of the
new graph only.

The record is contaminated material. It holds paths and URL paths of the
outside app. No role on the clean side reads it, and no part of it crosses
the wall.

## Limits

- `--max-read-bytes` applies to each input file, default 64 MiB. An input
  over it makes its section or row `unknown`.
- `authority.check` refuses a file over 256 MiB before this limit applies.
- Each JSON input nests at most 64 levels (`app_scan.require_shallow`).
- Web evidence compares the path and query of each URL, not its origin, so 2
  revisions on 2 hosts compare. 2 origins that serve other apps on the same
  paths are not told apart.

## Not done

- Code behavior inside a file: a changed digest says the bytes differ, not
  how the behavior differs. An analyst reads the 2 files for that.
- Capability matching: capability ids can change between revisions. `compare`
  stays the capability compare, and `compare-versions` lists
  `capabilities.json` only as a record that is `changed` or `unchanged`.
- Edges of a file that is in 1 graph only: they are `unknown`, because the
  graph of the other side has no node to compare with. The inventory row
  says that the file is added or removed.
- Runtime runs of `observe-run` (`C/runs/<run-id>/run.json`): the program,
  arguments and environment of 2 runs differ, and the command cannot prove
  that 2 runs are the same scenario.
- DOM, console, storage, websocket and script evidence of captures: their
  values depend on time and session. Only routes and HTTP exchanges compare.
- `C/units/`, `C/runs/` other than captures, and `C/quarantine/`: units
  describe the internal app, and quarantine bytes are covered by the
  inventory digests. Every other recorded JSON file of C, such as
  `report.json` or `gate1-packet.json`, compares as a record, and a
  `changed` row there can come from the internal app or a decision.
