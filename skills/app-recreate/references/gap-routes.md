# Static route inventory

## Design

`recreate routes --task C [--max-file-bytes N] [--max-routes N] [--json]`
lists the route patterns that the code of the outside app suggests. It reads
text only. It never requests a route and never runs code of the app.

Inputs, each read through `authority.check` with `retry=False`, each passed
through `app_scan.require_shallow` and its schema:

- `C/inventory.json`: the files with the role `source`. Each file is read
  from `C/quarantine/src/` and must match the SHA-256 of its inventory row.
- `C/capabilities.json`: the placements, for the capability proposals.
- Each `C/runs/<capture-id>/capture.json` that has a record in A: its stored
  scripts (`.js`) and source map originals (`.src`). Each body must match the
  SHA-256 of its capture row.

Records, both on C, both recorded in A with `authority.record`:

- `C/routes.json` (schema `routes`): `inputs` (the digests of the inputs that
  it read), `summary`, `routes`, `groups`, `unread`, `edits` and `unknowns`.
  A route row has `pattern`, `method`, `classification` (`page`, `api`,
  `static`, `redirect`, `unknown`), `confidence` (`declared`, `derived`,
  `guessed`), `rule` and `source` (`origin` `tree` or `script`, `path`,
  `line`).
- `C/route-edits.json` (schema `capability-edits`): the proposals, for
  `recreate curate --task C --edits FILE`. It is written only when 1 or more edits exist.
  A run with no edit deletes an earlier `C/route-edits.json` and its record.

Exit codes: 0 done (also with 0 routes), 1 internal error (the record fails
its own schema), 2 refused (a missing, changed or damaged input, a source or
script body that differs from its row, a bad option).

Limits: `--max-file-bytes` (default 4 MiB) per text file; a larger file is
listed in `unread`. `--max-routes` (default 20000) rows; at the limit the
scan stops, `summary.truncated` is true, and an unknown says so. A pattern
is at most 512 characters. Each regular expression has bounded repeats, so a
scan is linear in the text size.

Locks: the command takes `state.transition(t)` from its first read to its
last write. It writes nothing to D or K.

Not done by design: no request, no run of code, no join with the routes that
a capture reached. The list "Not done" below gives each gap with its reason.

## Rules

Confidence:

- `declared`: the code states the pattern as 1 literal in a route
  registration: a route table entry with a leading `/`, a route element, a
  server registration.
- `derived`: a fixed rule makes the pattern from a fact that is not 1 full
  route literal: a file path in a file-route folder, a relative route table
  entry (a `/` is put in front), or a declared literal with `${...}` parts.
- `guessed`: a path literal passed to a navigation call, a link attribute, a
  location assignment or a request call (`fetch`, `axios`, `$http`). Also a
  derived pattern with `${...}` parts.

Each `${...}` becomes `:param`. A guessed pattern loses its `?` query and
`#` fragment. `//` becomes `/`. A trailing `/` goes, except for `/`. A value
that starts with `//`, `.` or a scheme is not a route.

Rules (`rule`):

| Rule | Matches | Confidence |
| --- | --- | --- |
| `file-route` | `pages/**` (`.js`, `.jsx`, `.ts`, `.tsx`, `.vue`, `.mdx`), `app/**/page.*` and `app/**/route.*`, `routes/**/+page.svelte` and `routes/**/+server.*` | derived |
| `route-table` | `path: '<value>'` in a file that names `routes`, `Router`, `createRouter`, `createBrowserRouter` or `RouterModule` | declared, derived when relative |
| `route-element` | `<Route ... path="...">`, `<Redirect ... from="...">` | declared, derived when relative |
| `server` | `<receiver>.<method>('/x')` for the receivers `app`, `router`, `server`, `fastify`, `route`, `routes`, `r`, `e`, `g`, `mux`, `engine`, `bp`, `blueprint`, `hono`; `http.Handle('/x')`; `@GetMapping("/x")` and its kin | declared |
| `django` | `path('x/')` in a Python file that names `urlpatterns` | derived |
| `navigation` | `navigate`, `navigateTo`, `navigateByUrl`, `push`, `goto`, `redirect`, `assign` with `'/x'`; `to=`, `href=`, `routerLink=`; `location = '/x'` | guessed |
| `request` | `fetch('/x')`, `axios('/x')`, `axios.get('/x')`, `$http.get('/x')`, `this.http.get('/x')` | guessed |

A file-route segment `[x]` becomes `:x`, `[[x]]` becomes `:x?`, `[...x]`
becomes `*x`, `[[...x]]` becomes `*x?`. `index` and a group segment `(x)`
or `@x` go. A segment that starts with `_` excludes the file.

Classification, first match wins:

1. The rule states it: `pages/api/**`, `route.*` and `+server.*` give `api`;
   a `<Redirect>` element or a `redirect` call gives `redirect`; for a server
   or route table match, the word `static` in the same line (at most 200
   characters on each side) gives `static`, the word `redirect` gives
   `redirect`.
2. A segment `api` gives `api`.
3. A last segment with a file extension gives `static`.
4. The default of the rule: `page` for `file-route`, `route-table`,
   `route-element` and `navigation`; `api` for a server registration with
   the method POST, PUT, PATCH or DELETE; `unknown` for every other row.

Example: `app.get('/users/:id', show)` gives `/users/:id`, method `GET`,
`unknown` (a GET handler can return a page or data), `declared`.
Counterexample: `cache.get('/users')` gives no row: `cache` is not a server
receiver.

Groups: the group of a pattern is its first literal segment. A param segment
(`:x`, `*x`) is skipped. A leading `api` segment and a version segment
(`v1`) join the next literal segment: `/api/v1/users/:id` is in `api-v1-users`.
A pattern with no literal segment is in `root`.

Capability proposals (TD-02: the capability list had 1 capability per
folder):

1. Each source file with routes goes to the group that holds most of its
   rows (a tie goes to the first group by name).
2. A capability whose files hold 2 or more groups keeps the group with most
   files (a tie goes to the first group by name). A `split` edit moves each
   other group to a new capability `routes-<group>`.
3. When parts of 1 group come from 2 or more capabilities, a `merge` edit
   joins the extra parts into the first candidate of the group.
4. A group with rows from scripts only gets an `add` edit with the capture
   ids that hold its rows.
5. A new id that exists already gets `-2`, `-3` and so on.

## How to use it

Run it after `capabilities` and, for a web task, after `web capture` or
`web bundle`, before `curate`. The analyst reads `C/routes.json` and the
proposals, edits `C/route-edits.json` into a copy when a proposal is wrong,
and runs `recreate curate --task C --edits <copy>`. Run `graph` again after
`curate`. The observer uses each `page` row as a candidate target of a
scenario, and lists the rows that no scenario reached as unknowns. Each row
is outside text: it stays on C and never goes into a draft.

Example:

```
recreate routes --task C
{
  "artifact": "<C>/routes.json",
  "edits": 2,
  "edits_file": "<C>/route-edits.json",
  "files": 9,
  "groups": 3,
  "routes": 12,
  "scripts": 1,
  "truncated": false,
  "unread": 0
}
```

`--json` prints the whole record. `edits_file` is null when no edit exists.

stderr: `recreate routes: 12 routes in 3 groups from 9 files and 1 script(s), 0 unread, 2 edits`.

## Not done

- No request and no run of the app: the ticket keeps the command static.
- Prefixes of a parent route, a mounted router (`app.use('/api', router)`),
  a Django `include()` or a class-level `@RequestMapping` are not joined to
  the child pattern: this needs data flow across files. An unknown says so.
- A route that the code builds from variables, a configuration file or a
  database is not found: only literals are read.
- No framework file convention beyond the table: Remix flat routes, Rails,
  Laravel, ASP.NET and Phoenix routes need their own parsers.
- A `<Route>` element whose `path` comes after an attribute that holds `>`
  is not read: the element scan stops at the first `>`.
- No join with `routes.discovered` and `routes.reached` of a capture: those
  are observations, and the observer owns them.
- The command does not apply its proposals: `curate` applies an edits file
  after an analyst reads it.
- A capability that keeps a group in 2 capabilities is not merged: a merge
  takes the whole capability with its other files.
