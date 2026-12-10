# Static flow of JavaScript

`recreate flow` traces, without running code, where the value of each
variable comes from and goes to, who calls each function, what each function
returns, and which outer variables each function captures. A form that the
analysis cannot follow is an explicit unknown with its place. A wrong edge is
worse than an unknown: when a fact is not certain, the record says so.

## Design

- Input: `--task C`. The trusted `C/inventory.json` (`authority.check`,
  `retry=False`, `require_shallow`) and the acquired bytes under
  `C/quarantine/src/`. A file whose bytes differ from its inventory digest
  refuses the run. `--file PATH` (repeatable) limits the run to inventory
  files. `--name NAME` prints the answer for 1 name. `--json` prints the
  whole record.
- Files: every inventory file with the language `javascript` (`.js`, `.mjs`,
  `.cjs`, `.jsx`). A `typescript` file is listed as unread.
- Tokens: `tokenizer.py` (read-only) gives the tokens. `flow.py` joins
  punctuators, matches brackets, finds functions, classes, blocks and
  scopes, declarations, references, calls, returns and assignments.
- Record: `C/flow.json`, schema `flow`, recorded in A with
  `authority.record`. The run takes `state.transition(t)` first. It never
  writes D, K or O.
- Fields: `schema_version`, `task_id`, `summary`, `files` (path, mode),
  `unread` (path, reason, line), `functions`, `bindings`, `calls`,
  `unknowns`, `globals`. Each id starts with its type: `fn:`, `b:`,
  `call:`, `u:`, then `<path>:<line>:<column>`.
- Exit codes: 0 done, 1 internal error (the record fails its schema), 2
  refused (not a task, a changed record, a changed source, a path that is not
  a JavaScript file of the inventory, the row limit).
- Limits: 1 MiB per source file (`too-large`), the lexer work budget of
  `tokenizer.py` and a flow work budget per file (`work-limit`), bracket
  depth 64 (`nesting`), 200000 rows in the record (refused: name fewer files
  with `--file`).
- A file that holds a form that the analysis cannot place safely (JSX, a
  bracket that does not close, a pattern it cannot read) is unread with its
  reason and line. Its names give no edge.
- Not done: see the list at the end of this file.
