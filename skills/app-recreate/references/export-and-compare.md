# Export and compare

## Export

`recreate export --task C [--dest DIR]` writes the units that passed GATE 2 to
a standalone git repository. The default destination is `destination_path` of
the GATE 1 decision. It never pushes. The operator owns the repository.

Before it writes, it checks:

- each unit is marked `build` and its `verify.json` says `passed`;
- each file has the SHA-256 of that record, and no other file is in the
  unit folders or in `K/out/`;
- no file is a licence or notice file, or has the bytes of a file of the
  outside app;
- 2 units do not write different bytes to 1 path.

`K/units/<unit>/out/<path>` becomes `<path>` in the repository. The export
adds 3 files:

- `capabilities.json`: the internal capability list. It keeps the
  capabilities of earlier exports and replaces those of this export;
- `assets-needed.json`: the asset checklist. Each slot has the status
  `needed` and the capabilities that use it. The operator supplies the assets;
- `.recreate/export-record.json`: each exported file with its SHA-256 and its
  owner, a unit id, `@scaffold` or `@generated`. Commit it with the app.

The destination must be empty or a git repository, outside every multi-herdr
checkout and the state base:

- **New**: it starts a repository on `main` and commits.
- **With commits**: the tree must be clean. It commits on the new branch
  `recreate/<task id>`. When nothing differs, it makes no branch.

Each export adds to the repository. It removes a file only when the owner of
the file is exported again without it. A unit that did not pass keeps its
files and its capability. A file that no record owns stays. The export stops
with exit 2 and names each file that a person changed or added, when the
export would overwrite or remove it.

A verified copy of the tree and `export-manifest.json` stay in
`K/export-stage/`.

| Exit | Meaning |
| --- | --- |
| 0 | exported |
| 1 | git failed |
| 2 | refused: no unit passed, a bad destination, uncommitted changes, the branch exists, or a person changed a file that the export writes or removes |
| 3 | staged: this pane cannot write the destination |
| 5 | integrity failure |

On exit 3, the output holds a `command`. Send that exact command to the
operator, who runs it outside the sandbox. Never copy the files by hand.

## Compare

`recreate compare <outside-list> <inside-list> [--map FILE]` compares 2
capability lists (schema
`capability-list`). Use it for an outside list against the `capabilities.json`
of the internal app, or for 2 revisions of the outside app.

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
list.

`--map` is a JSON object `{"<outside_id>": "<internal_id>"}` for ids that
differ. 2 outside ids must not map to 1 internal id.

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
