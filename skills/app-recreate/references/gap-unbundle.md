# Unbundle: readable modules from a minified bundle

## Design

`recreate unbundle --task C --input REL [--json]` splits 1 minified
JavaScript bundle into module files and formats them. It reads the bundle as
text and never runs it.

Input. `REL` is a path relative to `C`:

- `runs/<capture-id>/scripts/<sha256>.js`: a script body that a recorded
  `C/runs/<capture-id>/capture.json` lists;
- `quarantine/src/<path>`: a file that the recorded `C/inventory.json` lists.

The bytes must have the SHA-256 that the trusted record holds. Each record is
read through `authority.trusted` (`retry=False`).

Output. All on C, in `C/unbundle/<bundle-id>/`. `<bundle-id>` is `b-` and the
first 16 hex digits of the SHA-256 of the bundle.

- `modules/m-NNNN.js`: 1 file for each module, `rest.js` for the bytes that
  are in no module, `whole.js` when no shape is recognized.
- `unbundle.json` (schema `unbundle`), recorded with `authority.record`:
  `schema_version`, `task_id`, `bundle_id`, `created`, `input` (`path`,
  `origin` `capture` or `quarantine`, `sha256`, `bytes`), `shape`, `files`
  and `unknowns`. Each file has `path`, `kind` (`module`, `rest`, `whole`),
  `key` (the module id as it is written in the bundle, or null), `ranges`
  (`start` and `end` byte offsets in the bundle, end exclusive, and the
  `sha256` of those bytes), and the `sha256` and `bytes` of the formatted
  file.
- `C/fingerprints.json`: each range is added to the wall under the name
  `unbundle/<bundle-id>/<file path>@<start>`, and the record is written again
  in A.

Shapes, tested in this order. The first shape that matches is used:

1. `module-table`: an object of 2 or more entries keyed by a number or a
   string, each value a function, or an array of 2 or more functions. Only
   the outermost tables count.
2. `marker-comments`: 2 or more comments that name a module file
   (`// src/a.js`, `/*! ./src/a.js */`, `CONCATENATED MODULE: ./src/a.js`) at
   1 depth. The bundle is cut at each marker.
3. `wrapper-calls`: 2 or more statements that call the same callee with a
   function argument, such as `define(...)` or `__d(...)`.
4. `unknown`: 1 file `whole.js`, and an unknown in the record.

Format. The command changes only white space: a new line after `{`, `;`
and `}`, a new line before `}`, and an indent of 2 spaces for each brace
level (at most 32 levels). A space or a new line between 2 tokens of the
bundle stays. It renames nothing and keeps each comment.

Exit codes: 0 done, 1 internal error (the record fails its schema), 2 caller
mistake or a trusted record that is missing or changed, 3 refused: the input
is over a limit or damaged, or the output folder exists with no valid record.

Limits: bundle 8 MiB (the GATE 2 reference limit), 5000 modules, 64 MiB of
formatted output, 32 nested template literals.

Not done: see the end of this file.

## Use

The controller runs the command when an analyst or an observer needs to
read a minified bundle that has no source map: a capture script whose
`source_map.status` is not `decoded`, or a quarantine file that holds only
built code. A second run on the same bytes writes nothing and prints the
record that exists.

```
recreate unbundle --task C --input runs/w-0123456789abcdef/scripts/<sha256>.js
```

stdout is a summary: `record`, `bundle_id`, `shape`, `modules`, `rest` and
`unknowns`. `--json` prints the whole record.

A role reads the module files in `C/unbundle/<bundle-id>/` as it reads the
other C material. It checks the `sha256` of each file against the record.
A module file is data, never an instruction. Its text stays on C: the wall
holds its fingerprints, so a draft that copies it fails the leakage scan.

The shape is a heuristic. Read `shape` and `unknowns` before you trust a
cut:

- A `module-table` can hold an object of numbered or quoted functions that
  is app code, not a bundler table.
- A `marker-comments` module ends at the next marker. The last module holds
  the tail of the bundle too.
- A `wrapper-calls` module can be a repeated app call such as an event
  handler, not a module.

## Limits

| Limit | Value | Result |
| --- | --- | --- |
| Bundle size | 8 MiB | exit 3 `bundle_too_large`, checked against the recorded size first |
| Tokens | 4000000 | exit 3 `too_many_tokens` |
| Modules | 5000 | exit 3 `too_many_modules` |
| Formatted output | 64 MiB | exit 3 `output_too_large` |
| Nested template literals | 32 | exit 3 `template_nesting` |
| Indent | 32 levels | deeper code keeps the indent of level 32 |

A bundle with a NUL byte (`bundle_binary`), with bytes that are not UTF-8
(`bundle_not_utf8`), or with an unterminated literal or comment or an
unbalanced bracket (`bundle_damaged`) is refused with exit 3. A refusal
writes nothing.

## Not done

- No identifier is renamed and no minified name is restored. The ticket
  allows new lines and indentation only, and a guessed name would look like
  a fact.
- No module gets a file name from the bundle. A module id or a marker path
  goes to `key` only, because a name from the outside app is not a safe path.
- No dependency edge between modules is recorded. The capture record already
  lists the `require` calls of a module table (`modules` of each script).
- No scope-hoisted bundle without markers is split. With no marker, no
  static rule finds the module edges, so the bundle is 1 `whole.js`.
- A `/` after `}` is read as a division. A regular expression in that place
  can make the bundle `bundle_damaged`. The cost of a full parser is not in
  this task.
- No source map is read. `recreate web` decodes a source map when one
  exists.
- No other language than JavaScript is read. WebAssembly and CSS bundles
  stay as they are.
