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
adds 2 files:

- `capabilities.json`: the internal capability list;
- `assets-needed.json`: the asset checklist. Each slot has the status
  `needed` and the capabilities that use it. The operator supplies the assets.

The destination must be empty or a git repository, outside every multi-herdr
checkout and the state base:

- **New**: it starts a repository on `main` and commits.
- **With commits**: the tree must be clean. It commits on the new branch
  `recreate/<task id>`. That branch holds only the files of this export: files
  of the old branch that are not in it are removed there. When nothing
  differs, it makes no branch.

A verified copy of the tree and `export-manifest.json` stay in
`K/export-stage/`.

| Exit | Meaning |
| --- | --- |
| 0 | exported |
| 1 | git failed |
| 2 | refused: no unit passed, a bad destination, uncommitted changes, or the branch exists |
| 3 | staged: this pane cannot write the destination |
| 5 | integrity failure |

On exit 3, the output holds a `command`. Send that exact command to the
operator, who runs it outside the sandbox. Never copy the files by hand.

## Compare

`recreate compare <outside-list> <inside-list> [--map FILE]
[--out-selection PATH]` compares 2 capability lists (schema
`capability-list`). Use it for an outside list against the `capabilities.json`
of the internal app, or for 2 revisions of the outside app.

It prints JSON (schema `capability-compare`) with 3 groups:

- `only_outside`: capabilities that the inside list does not have;
- `only_inside`: capabilities that the outside list does not have;
- `in_both`: each with a status `unchanged`, `changed` or `unknown_coverage`,
  and the added and removed behaviors.

Status is `unknown_coverage` when a side has no behaviors, or when the
behaviors are equal but a side has unknowns. Behavior text is compared without
case and extra spaces. The behaviors of an exported list come from the unit
specs, so their words differ from the outside list.

`--map` is a JSON object `{"<outside_id>": "<internal_id>"}` for ids that
differ. 2 outside ids must not map to 1 internal id.

`--out-selection` writes the `only_outside` and `changed` capabilities as a
pending capability list. It does not overwrite a file that differs.

Exit 0 done, 2 caller mistake.

## Grow the internal app

1. Run `acquire`, `capabilities` and `graph` on the new revision.
2. Run `compare` with the new list, the internal list and `--out-selection`.
3. Show the operator the 3 groups. The operator marks `build`, `later` or
   `never` at the GATE 1 of the new task.
4. Export to a destination with no commits, or to a copy of the internal app.
   Merge by hand. Do not replace the internal app with the new branch: that
   branch lacks the capabilities of earlier exports.
