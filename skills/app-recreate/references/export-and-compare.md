# Export and compare

## Export

`recreate` has no export command yet. Passed unit files stay in
`K/units/<unit>/out/`. The operator names the destination at GATE 1, and it
must be outside every multi-herdr checkout and the state base. Never copy the
files there by hand, and never push.

## Compare

`recreate compare <outside-list> <inside-list> [--map FILE]
[--out-selection PATH]` compares 2 capability lists (schema
`capability-list`). Use it for an outside list against an internal list, or
for 2 revisions of the outside app.

It prints JSON (schema `capability-compare`) with 3 groups:

- `only_outside`: capabilities that the inside list does not have;
- `only_inside`: capabilities that the outside list does not have;
- `in_both`: each with a status `unchanged`, `changed` or `unknown_coverage`,
  and the added and removed behaviors.

Status is `unknown_coverage` when a side has no behaviors, or when the
behaviors are equal but a side has unknowns. Behavior text is compared without
case and extra spaces.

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
