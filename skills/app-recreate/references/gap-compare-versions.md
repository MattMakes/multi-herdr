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
