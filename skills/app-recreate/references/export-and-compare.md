# Export and compare

## Export

`recreate export --task C [--dest DIR]` writes the units that passed GATE 2 to
a standalone git repository. The destination is `destination_path` of the
GATE 1 decision in O. A `--dest` with another path is refused with exit 2. It
never pushes. The operator owns the repository.

Before it writes, it checks:

- the task has no unresolved task-level domain incident, and an exported unit
  has no unit incident. A halted task stops the export with exit 2;
- each unit is marked `build`, and its `verify.json` passes the schema
  `unit-verify`, names this task and this unit, and says `passed`. The record
  counts only when it is newer than the unit spec, the contract record, the
  stand-in bundle, the records of its upstream units and its last review. A
  unit with an older record is not exported, and its dependents are not
  exported either. Independent units still export. A selected unit whose GATE
  2 pass does not match the files in K stops the export with exit 5;
- each file has the SHA-256 of that record, is a regular file of at most
  1,000,000 bytes, and no other file or unreadable folder is in the unit
  folders or in `K/out/`. Each passed record lists the same `K/out/` files;
- `K/contract.json` matches `K/contract-record.json`, and `C/graph.json` has
  a `capability_list_sha256` equal to the SHA-256 of `C/capabilities.json`.
  The `depends_on` list of each capability comes from the unit nodes of the
  graph;
- no file name starts with `LICENSE`, `LICENCE`, `NOTICE` or `COPYING`, in
  any case, and no file has the bytes of a file of the outside app;
- 2 units do not write different bytes or modes to 1 path. No path is a file
  and also a folder of another path, and no 2 paths differ only in case or
  Unicode form. No path is in `.git`, and no unit writes a generated name.

`K/units/<unit>/out/<path>` becomes `<path>` in the repository. A file that
is executable in K is executable in the commit. The export adds 3 files:

- `capabilities.json`: the internal capability list. Each capability has its
  clean id as `capability_id`, and the title and summary of its handed-off
  spec. It keeps the capabilities of earlier exports and replaces those of
  this export;
- `assets-needed.json`: the asset checklist. Each slot has the status
  `needed` and the capabilities that use it. The operator supplies the assets;
- `.recreate/export-record.json`: each exported file with its SHA-256 and its
  owners: unit ids, `@scaffold` or `@generated`. 2 units that export the same
  bytes to 1 path both own it. Commit the record with the app.

The destination must be empty or a git repository with its own `.git`
folder, outside every multi-herdr checkout and the state base:

- **New or with no commit**: the index and the work tree must be empty. It
  commits on `main`.
- **With commits**: the tree must be clean. It commits on the new branch
  `recreate/<task id>`. When the tree is already the result, or that branch
  already holds the same tree, it reports `unchanged` and makes no commit.

A `.git/index.lock` in the destination stops the export with exit 2. The 3
metadata files of an earlier export count only in the form that an export
writes: known fields, clean ids, and text that passes the leakage scan of the
task. Other content stops the export with exit 2:

- each record row has a path outside `.git` and `.recreate`, that passes the
  leakage scan, and exactly the fields `sha256`, `mode` and `owners`:
  `sha256` is 64 lowercase hex digits, the mode is `100644` or `100755`, and
  the owners are clean unit ids, `@scaffold` or `@generated`;
- each asset row has `kind` equal to the prefix of its slot, an integer
  `width` and `height`, the status `needed`, and `used_by` of clean ids.

A file of the committed tree that the export does not write, with the bytes
of a file of the outside app, stops the export with exit 5. This check also
runs before the export reports `unchanged`. The export trusts a record row
only for a path that git tracks in HEAD. A changed
scaffold file stops the export with exit 2, and the units of earlier exports
stay.

Under the task transition, before it publishes, the export checks again
GATE 1, the task incidents, the current passes and the records of GATE 2. A
change stops it. Under the index lock, it checks that `HEAD` and `.git` are
the ones that it checked, that the index holds no change that a person staged,
and that each file that it writes or removes is unchanged. A file that it
writes must still exist. A change stops it, and it restores the files. A
staged change stays in the index. Keep exclusive access to the destination
repository while an export runs. No program may hold a destination file open
for writing, and no person may save to the destination: a save in a window of
2 system calls, or a write through a file descriptor opened before the export
replaced the file, is lost, and the export still succeeds. The export prints
this advice as 1 stderr line at the start of each delivery.

The export runs no git hook, filter or fsmonitor, and it reads no system or
global git config. It refuses a repository whose config sets `filter.*`,
`include.*` or `includeIf.*`. It writes each file through real folders only:
a symlink, a file or a name that differs only in case on the path of a write
stops the export with exit 2. It stages the exact bytes and modes, and it
checks the git tree against them before it commits. It names each git path
as a literal path, never as a pattern.

Each export adds to the repository. It removes a file only when every owner
of the file is exported again without it. A unit that passes with no file of
its own still removes its earlier files. A unit that did not pass keeps its
files and its capability. A file that no record owns stays. The export stops
with exit 2 when it would replace a file of an owner that it does not export
again with other bytes, or when it would overwrite or remove a file that a
person changed or added. When a write fails, the export restores each file
that it changed and stops with exit 2.

A replacement links the present file under a spare name before it renames
the new file over it, and a new file gets its path by a hard link. The
destination file system must support hard links. On a file system without them, such as exFAT, the export restores
the files and stops with exit 2 (`cannot write <file>`). When the export
cannot put back a file that a person changed during the write, that file
stays in its folder under a `.recreate-<hex>` name, and the error names it.

Before it commits, the export runs the `build` and then the `test` commands of
the contract in the verification sandbox, on a copy of the full tree that it
commits. The `integration` field of the manifest holds the result:

- `passed`: each command exits 0;
- `failed`: a command does not exit 0. The export commits nothing and exits 6.
  The manifest note names the command and its exit code only. The output of
  the command goes to stderr;
- `not-tested`: the contract has no test command. The output says that the
  tree is not tested;
- `unverified`: no OS sandbox is usable here, so nothing ran, or the
  committed tree holds a submodule or another entry that the check cannot
  copy. `integration.excluded` names such an entry. The output says that the
  tree is not tested;
- `not-run`: the export staged the tree for the operator, or the destination
  already holds the tree.

1 export runs at a time for each task and for each destination. A second
export stops with exit 2.

`K/export-stage/` holds `export-manifest.json` and `tree/`. `tree/` holds a
verified copy of each new and generated file of this export. The manifest
lists the files, their modes, the planned removals, the integration result
and its excluded paths, and in `retained` each earlier file that stays in the
committed tree but is not in `tree/`, with the digest and mode of the
committed file. A staged manifest gives the digest and mode that the export
record names. `export` records the manifest in A. It holds no path of C or D.

| Exit | Meaning |
| --- | --- |
| 0 | exported, or unchanged |
| 1 | git failed |
| 2 | refused: a halted task, no unit passed, a bad destination, a `--dest` other than the GATE 1 destination, a `.git/index.lock`, earlier metadata that an export did not write, uncommitted changes, a git config that runs a program, the branch exists with another tree, another export runs, an owner conflict, an unsafe path, a failed write, a person changed a file that the export writes or removes, a person deleted a file that the export writes, a file that git does not track in HEAD is at a path that the export writes or removes, or a person staged a change while the export ran |
| 3 | staged: this pane cannot write the destination |
| 5 | integrity failure |
| 6 | integration failure: a contract command fails on the exported tree |

On exit 3, the stdout JSON holds a `command`. Send that exact command to the
operator, who runs it outside the sandbox. Never copy the files by hand.

## Compare

`recreate compare <outside-list> <inside-list> [--map FILE]` compares 2
capability lists (schema
`capability-list`). Use it for an outside list against the `capabilities.json`
of the internal app, or for 2 revisions of the outside app. To compare 2
revisions of the outside app by files and evidence, and not by capability ids,
use [compare-versions](gap-compare-versions.md).

It prints JSON (schema `capability-compare`) with 3 groups:

- `only_outside`: capabilities that the inside list does not have;
- `only_inside`: capabilities that the outside list does not have;
- `in_both`: each with a status `unchanged`, `changed` or `unknown_coverage`,
  and the added and removed behaviors.

Status is `unknown_coverage` when a side has no behaviors, or when the
behaviors are equal but a side has unknowns. Prose is compared without case
and extra spaces. Text in double quotes or backticks keeps its case and
spaces. When 1 list is exported (kind internal) and the other is not,
behaviors that differ give unknown_coverage, not changed. The behaviors of an
exported list come from the unit specs, so their words differ from the outside
list. An unknown in either row gives `unknown_coverage`, also when the
normalized behaviors differ.

Compare matches 2 capabilities by `clean_id`. Each capability needs a valid
`clean_id`, and 1 list must not hold 1 `clean_id` 2 times. Else compare exits
2. 2 lists of 1 state base give a capability the same `clean_id`. When 0 rows
match, the stderr hint names `--map`. When compare pairs rows by `clean_id`
across 2 lists with different `task_id` values, it prints a stderr line. If
the 2 lists come from 2 different apps, run compare again with `--map FILE`.

`--map` is a JSON object `{"<outside_id>": "<internal_id>"}` for pairs that
`clean_id` does not match. 2 outside ids must not map to 1 internal id.

A map entry whose internal id is not in the inside list is refused with exit
2. An input over 16 MiB, a repeated key or an invalid Unicode value is refused
with exit 2.

Exit 0 done, 2 caller mistake.

## Grow the internal app

1. Run `acquire`, `capabilities` and `graph` on the new revision.
2. Run `compare` with the new list and the internal list. The stderr summary
   names the `only_outside` capabilities.
3. Show the operator the 3 groups. The operator marks `build`, `later` or
   `never` at the GATE 1 of the new task.
4. Export to the internal app. The new branch holds the earlier capabilities
   and the new ones. The operator merges the branch.
