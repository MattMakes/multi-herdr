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

## Use

`recreate flow --task C [--file PATH]... [--name NAME] [--json]`

- Without `--name` and `--json`, stdout is a summary: the record path and the
  counts. stderr has 1 line for humans.
- `--name NAME` prints each binding and each function of that name, with
  their full rows. A name with no match prints empty lists and exits 0.
- Run it at any phase after `acquire`. It reads, and it writes only
  `C/flow.json`. A new run replaces the record.
- An analyst reads the record before writing the behavior rules of a unit.
  The record is contaminated material: no path, identifier or text of it may
  go into a draft. The leakage scan refuses such a draft.

## Record rows

- A function: `name` (declared, inferred from the binding that holds it, or
  the method key), `kind`, `params`, `returns` (value summaries), `calls`
  (the calls in its body), `callers` (the calls whose target it is),
  `callers_complete`, `captures` (outer bindings that it reads or writes).
- A binding: `kind`, `sources` (where its value comes from: `via` is
  `init`, `assign`, `compound`, `update`, `default`, `argument`,
  `destructure`, `iteration`, `import`, `declaration` or `catch`), `uses`
  (`call`, `argument` with `index`, `assigned`, `stored`, `returned`,
  `exported`, `iterated`, `destructured`, `read`, `written`) and `gaps`.
- A call: `kind`, `callee`, `binding`, `target` and `reason`. A call has a
  target only when the callee binding has exactly 1 value and that value is
  a function, directly or through at most 8 aliases. Otherwise `target` is
  null and `reason` says why. `reason` `shared-top-level` with a target means
  that the edge holds unless another script changes that global name.
- A value summary: `kind` `binding`, `function`, `call` (with `ref`),
  `literal`, `global`, `import`, `class`, `none`, `caught`, `spread`,
  `unknown`, or `expression` with `reads` (the bindings that it names).
- `gaps`: `eval` and `with` (a dynamic form can write the name),
  `arguments` (the function reads `arguments`), `unknown-callers` (a
  parameter of a function whose callers are not all known),
  `shared-top-level` (a top-level name of a script file).

## Example

For `web/app.mjs`:

```
function add(a, b) { return a + b; }
export function main() { return add(1, 2); }
```

`recreate flow --task C --name add` prints 1 binding of kind `function` and
1 function with 1 caller (the call on line 2), `callers_complete` true and 1
return of kind `expression` that reads `a` and `b`. The binding `a` has 1
source: `via` `argument`, `kind` `literal`, `call` set to that call.

## Unknowns

Each of these forms is a row in `unknowns` with its file, line, column and
function: `eval` (direct or as a member call), `function-constructor`,
`with`, `computed-call` (`obj[key](...)`), `dynamic-import` (an `import()`
whose argument is not 1 string), `string-timer` (`setTimeout` or
`setInterval` with a string or template), `template` (a template with
`${...}`: the names inside are not traced), `arguments`.

A direct `eval` makes every name that resolves past its function dynamic: such
a reference gets no binding and its call gets the reason `dynamic`.

## Not done

- TypeScript files: type annotations look like references. They are unread
  with the reason `typescript`.
- JSX: element text looks like references. A file with JSX is unread.
- Names inside template substitutions: the token source keeps a template as
  1 token. Each such template is an unknown.
- Calls across files: an imported name is a source of kind `import` with its
  module and name. The call gets the reason `import`, not a target.
- Member calls (`obj.method()`, `fn.call()`, `fn.apply()`, `fn.bind()`):
  dynamic dispatch. The reason is `member`.
- Properties of objects: the record follows bindings, not object fields or
  array elements. `obj.x = v` is a use `stored` of `v`.
- Class constructors and `this`: `new C()` of a class gets the reason
  `class`. Class fields are not bindings.
- Getters, setters, proxies, `Reflect`, `Function.prototype` changes and
  generator `yield` values: not followed.
- Control flow: sources are not ordered and not conditioned on branches.
  `returns` lists every return; a function can also end without one.
- Annex B sloppy-mode forms: a function declaration in a block binds in that
  block. A `label:` after a line break that has no `;` before it can be read
  as a reference.
- A body of `for` or `with` that is not a block and starts with a statement
  word, a pattern with a member target (`[a.b] = c`), an import that the
  reader does not know, and a `class` with an unusual heritage: the file is
  unread with the reason `unsupported` and the line.
- Correctness is shown by fixtures and by a run on 27 real files. No fuzzing
  or adversarial verification has run.
