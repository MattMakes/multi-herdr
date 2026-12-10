# Compare a source tree with a shipped bundle

## Design

`recreate compare-bundle --task C [--web-task W] [--json]`

Inputs, both read through their records in A:

- `C`: a task with a source tree (`acquire` of a folder, a git URL or an
  archive). The command reads `C/inventory.json` and the files of
  `C/quarantine/src/`.
- `W`: a task with 1 or more recorded captures (`web capture`, `web har`,
  `web bundle`). The default is `C`. The command reads each
  `W/runs/<capture-id>/capture.json` and the script bodies and source-map
  originals that it names in `W/runs/<capture-id>/scripts/`.

Record: `C/compare-bundle.json` (schema `compare-bundle`), recorded in A.
1 run replaces the earlier record. It holds paths of the source tree and
names of the outside app, so it stays on C. No part of it crosses the wall.

Fields: `task_id`, `web_task_id`, `created`, `source` (kind, ref, commit and
tree digest of the inventory), `captures`, `limits`, `source_files`,
`shipped`, `revision_evidence`, `summary` and `unknowns`.

Rules, in order, for each source file with a web extension:

1. `digest`: its SHA-256 equals the SHA-256 of an original. Status
   `shipped`, confidence `exact`.
2. `name`: 1 original name, after the scheme and `./` and `../` parts are
   removed, ends with the file path at a segment border, or the reverse, and
   no other file has that relation. The digests differ. Status `changed`.
3. `shingle`: the containment of the file shingles in the shipped shingles.
   0.5 or more is `shipped`, 0.2 to 0.5 is `shipped` with `low`, below 0.2 is
   `not-shipped`. Fewer than 16 tokens is `unknown`.

A shipped item is an original, or a script with no original. An item paired
by rule 1 or 2 is `sourced`. Else the containment of its shingles in the
source shingles gives `sourced`, `partial` or `no-source`.

Exit codes: 0 the record is written, 1 internal error (the record fails its
schema), 2 refused. A refusal writes no record:

- `C` has no trusted inventory, or it is a web task;
- `W` has no recorded capture;
- an inventory or capture fails its A record, is over 64 MiB, nests too deep
  or has the wrong shape;
- a script body, an original or a source file is missing, is not a regular
  file, or has another SHA-256 than its row.

Limits: 8 MiB for each text and 256 MiB of text in total. A text over a
limit is `unknown`, and the reason is in `unknowns`.

Not done: no execution of the outside app, no network, no git history
walk, no claim of the revision (counts only).
