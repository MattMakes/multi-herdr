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

Rules, in order, for each source file with a web extension (`.js`, `.jsx`,
`.mjs`, `.cjs`, `.ts`, `.tsx`, `.mts`, `.cts`, `.vue`, `.svelte`):

1. `digest`: its SHA-256 equals the SHA-256 of an original. Status
   `shipped`, confidence `exact`.
2. `name`: an original name, after the scheme and the `.`, `..` and empty
   parts are removed, and the file path end with the same path segments.
   The file with the most such segments wins. A tie pairs no file and adds
   an unknown. The digests differ. Status `changed`.
3. `shingle`: the containment of the file shingles in the shipped shingles.
   0.5 or more is `shipped`, 0.2 to 0.5 is `shipped` with `low`, below 0.2 is
   `not-shipped`. Fewer than 16 tokens is `unknown`.

A shipped item is an original, or a script with no original. An item paired
by rule 1 or 2 is `sourced`. Else the containment of its shingles in the
source shingles gives `sourced` (0.5 or more), `partial` (0.2 to 0.5) or
`no-source`.

Exit codes: 0 the record is written, 1 internal error (the record fails its
schema), 2 refused. A refusal writes no record:

- `C` has no trusted inventory, or it is a web task;
- `W` has no recorded capture, or is not a task;
- an inventory or capture fails its A record, is over 64 MiB, nests too deep
  or has the wrong shape;
- a script row or an original names a path outside its scripts folder;
- a script body, an original or a source file is missing, is not a regular
  file, or has another SHA-256 than its row.

Limits: 8 MiB for each text and 256 MiB of text in total. A text over a
limit is `unknown`, and the reason is in `unknowns`.

## Shingles

A token is a string literal (quote style kept, content not unescaped) or an
identifier of 3 or more characters that is not a keyword. Comments give no
token. Each side keeps only the tokens that the other side also has, so the
short names of a minifier and the long local names of the source drop out
of both. A shingle is 4 kept tokens in a row. Containment is the share of
the shingles of 1 text that the other side also has.

Confidence of a shingle result: `high` with 0.5 or more and 32 or more
shingles, `medium` with 0.5 or more and fewer shingles, `low` from 0.2 to
0.5. For `not-shipped`: `medium` with 32 or more shingles or fewer than 4
shared shingles, else `low`. A shingle result is never `exact`, and
`not-shipped` is never `high`: a transform can hide shipped code.

## Use

The controller or the operator runs it after `acquire` of the source and a
capture of the live app. Both are contaminated-side steps, so it runs any
time after them, also before GATE 1.

```
recreate acquire /work/shop-repo
recreate acquire https://shop.example --web --allow-origin https://shop.example
recreate web capture --task W --allow-origin https://shop.example --url https://shop.example/
recreate compare-bundle --task C --web-task W
```

stdout is a summary with the `artifact` path. `--json` prints the record.
stderr has 1 line with the counts. Read the record for each file:
`shipped` with `exact` is the live code, `changed` is a file that ships at
another revision, `not-shipped` is code that the live app does not run, and
`no-source` items are shipped code that the tree does not hold.

`revision_evidence` gives `mapped` (originals), `identical`, `changed` and
`absent`. Many `identical` and 0 `changed` suggest that the tree is the live
revision. The command makes no claim. To compare other revisions, acquire
each one as its own task and compare each with the same `W`.

## Not done

- No walk of git history: the command compares 1 tree. A history walk
  needs git objects of the outside app, and `acquire` takes 1 revision.
- No execution of a bundle and no network: the rules forbid both.
- No source-map position mapping of generated code to source lines: the
  originals give file-level evidence, and line evidence adds outside text to
  the record for no decision.
- No CSS, HTML or WebAssembly comparison: the captures store scripts and
  their originals only.
- No transpiler model: TypeScript types, JSX and template rewrites lower the
  shingle score. The bands and `low` state this limit.
- No connection to `recreate next`, `SKILL.md` or `process.md`: the
  integration task owns those files.
