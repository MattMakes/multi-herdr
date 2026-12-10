# Runtime reconcile

`recreate runtime-reconcile --task C [--json]` matches the static side of a
task with what its runs observed. It tells, for each known script or module,
whether a run loaded it, whether only a bundle holds it, or whether no input
shows it. It marks candidates for dead code. It changes no capability.

## Design

Inputs, each read through `authority.check` (`retry=False`), at most 64 MiB,
1 JSON object, `app_scan.require_shallow`, and valid to its schema:

- `C/inventory.json` (required). Its files of role `source` or `generated`
  are the known files. All roles count for attribution.
- `C/graph.json` (optional). It gives the importers of each known file.
- Each recorded `C/runs/<id>/capture.json`. A `bundle` capture is static: its
  scripts are known scripts. A `live` or `har` capture is a run.
- Each recorded `C/runs/<id>/run.json` of `observe-run`.

At most 1000 captures and runs. A file without an A record is not an input.
The command reads no script body, no quarantine file and no log.

Matching. A file of the inventory is matched by a runtime script when:

1. its SHA-256 equals the script SHA-256 (`sha256`);
2. its SHA-256 equals an `originals` text of the script map (`original`);
3. a source name or a module id of the script names it (`name`). A name is
   normalized: the `scheme://namespace` prefix, `?` and `#` parts, and the
   leading `/`, `./` and `../` go. It names a path that is equal to it or
   ends with `/<name>`. 2 or more such paths make the match ambiguous. A
   name with no `/` and no `.` is an opaque id and names nothing.
4. a run of `observe-run` launched with the file in `argv` (`argv`).

A bundle script is loaded when a live or har script has its SHA-256.

States, first match wins: `loaded`, `ambiguous` (only an ambiguous runtime
name), `bundled_only` (a bundle script, or a file that a bundle script
matches by rule 1 to 3), `never_seen`.

`dead_candidate` is `true` only for `bundled_only` when 1 or more live or har
captures exist and no capture gap exists. A file also needs no attribution
gap. `loaded` is `false`. Each other case is `null` with `unknown_reason`.

- Capture gap: `dropped`, `lost`, `failures` or `coverage_unknowns` of a live
  or har capture.
- Attribution gap: a live or har script that matches nothing (it can hold
  any file), or a script map with status `error` or `unavailable`.

A live or har script that matches no inventory file and no bundle script, or
that has a source name that names no file, is a row of `unmatched_runtime`.

Record: `C/runtime-reconcile.json`, schema `runtime-reconcile`, recorded with
`authority.record` under `state.transition`. Fields: `inputs` (each input id
and SHA-256), `files`, `bundle_scripts`, `unmatched_runtime`, `gaps`,
`summary`. It stays on C. Nothing of it crosses the wall.

Exit codes: 0 recorded; 2 refusal (no inventory, no run input, a changed or
missing record, an input over a limit, damaged or off-schema JSON); 1 the
record fails its own schema.
