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

## Use

The controller or the operator runs it after `acquire` and 1 or more runs
(`web capture`, `web scenario`, `web har` or `observe-run`). A `web bundle`
import of the shipped scripts makes `bundled_only` and dead-code candidates
possible. Run `graph` first to get `importers`. Run it again after each new
run: it writes the record again from all the inputs.

Example:

```
recreate runtime-reconcile --task <C>
{
  "artifact": "<C>/runtime-reconcile.json",
  "bundle_scripts": {"ambiguous": 0, "bundled_only": 1, "loaded": 1, "never_seen": 0},
  "dead_candidates": 2,
  "files": {"ambiguous": 0, "bundled_only": 1, "loaded": 3, "never_seen": 2},
  "gaps": 0,
  "unmatched_runtime": 0
}
```

`--json` prints the full record. Standard error has 1 summary line.

The analyst reads the record when it writes the capability list: a file or a
bundle script with `dead_candidate: true` is not evidence of a capability.
The record is a hint for a person or a role. It changes no capability.

## Limits

- 64 MiB for each JSON input, at most 1000 captures and runs.
- `loaded` means that a run loaded the code. It does not prove that a
  function of it ran. A bundle chunk loads all its modules.
- A process run shows only the files in its `argv`. The modules that the
  program imports are not seen, so a process run never makes a candidate.
- A web capture sees only browser scripts. A file that no bundle holds, such
  as server code, is `never_seen` with `unknown_reason` `not-in-bundle`.
- A name matches by its path end. A build that renames folders matches
  nothing, and its script is in `unmatched_runtime`.

## Not done

- Module-level trace of a process run: it needs a trace inside the OS
  sandbox of `observe-run`, which records no file access today.
- Execution coverage (functions or lines that ran): Chrome coverage is not
  part of a capture, and no capture records it.
- The app graph: no command writes one today. Only `C/graph.json` counts.
- Reverse name match (a source name longer than the path): it matches
  `node_modules/x/index.js` to `index.js` of the app and gives false loads.
- A change of the capability list: the ticket keeps the list as it is. The
  analyst or the operator removes a capability with `curate`.
- Duplicate JSON keys in an input are not refused: the inputs are recorded
  by `recreate` steps that write unique keys, and `authority.check` guards
  their bytes.
