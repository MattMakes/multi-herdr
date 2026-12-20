# API endpoints of the code, paired with a recording

## Design

`recreate endpoints --task C [--capture FILE]... [--json]` lists each HTTP
call site of the code and pairs each endpoint with the recorded requests of
the given web captures. It runs no code of the outside app and uses no
network.

Inputs, each read through `authority`:

- `C/inventory.json`: each file with the role `source` is read from
  `C/quarantine/src/`. Its bytes must have the SHA-256 of the inventory.
- Each `--capture` file: a `web-capture` record of this task, with its record
  in A, redacted, valid against its schema (the stand-in loader checks it).
- The stored script bodies of each given capture
  (`C/runs/<capture-id>/scripts/<sha256>.js`). The bytes must have the
  SHA-256 that the capture holds.

The record is `C/endpoints.json` (schema `endpoints`), recorded with
`authority.record`. Fields: `schema_version`, `task_id`, `captures` (path
and SHA-256 of each input capture), `endpoints`, `recorded_only`,
`unresolved`, `unread`, `unknowns`, `summary`. Each endpoint has `method`
(null when the code does not state it), `base`, `origin`, `template`,
`sites` (file, line, shape, `tree` or `script`), `status` (`paired` or
`static_only`), `match_count` and `matches` (capture, seq, method, path,
`exact` or `template`).

Exit codes: 0 the record is written. 1 internal error: the record fails its
own schema, nothing is written. 2 refused or caller mistake: no task, no
inventory, a changed record, a changed source or script, a bad capture, more
captures than the limit.

Limits: 4 MiB for each source or script, 128 MiB of text in total, 64 MiB for
the inventory, 16 captures, 10000 call sites, 20 listed matches for each
endpoint (`match_count` holds the full count).

Not done: see the list at the end of this file.

## Rules

1. Call shapes. `fetch(url, init)`; `xhr.open("METHOD", url)`;
   `<name>.get|head|post|put|patch|delete|options(url)` (a client library
   such as axios, jQuery, requests or an own wrapper);
   `axios|ajax|request({url, method|type})`.
2. A URL is a string literal (`'`, `"` or a backtick). A `${...}` in a
   backtick literal is a parameter `{param}`. A literal that a `+` follows
   gets a parameter at its end. The query and the fragment are removed.
3. The client shape counts only a literal that starts with `/`, `http://`,
   `https://` or `${`. So `map.get("key")` is not a call site.
   Example: `api.post("/v1/items")` is a site. Counterexample:
   `cache.get(key)` is not.
4. `fetch`, `open` and the config shape with a URL that is not a literal, or a
   URL that is only a parameter, give an `unresolved` row, not a guess.
5. The method: the shape name, the first `open` argument, or a literal
   `method:` (`type:`) in the call. A `fetch` with no `method` key is `GET`.
   A `method` key with no literal value gives `method` null.
6. `base`: `origin` for an absolute URL (then `origin` is set), `root` for a
   path that starts with `/`, `unknown` for a relative path or a path that
   starts with a parameter (an API base in a variable).
7. Pairing. A recorded `http` or `https` request pairs with an endpoint when
   the method is equal (or the endpoint method is null), the origin is equal
   for base `origin`, and the path matches the template: a parameter matches
   1 segment. Base `unknown` matches the end of the path at a segment border.
   `exact`: the template has no parameter, base is not `unknown`, and the path
   is equal. Else `template`.
8. A request that pairs with no endpoint is `recorded_only`, grouped by
   method, origin and the id template of the stand-in. A document, script,
   style, image, font or media request is not listed: `summary` counts it as
   `recorded_excluded`.
9. Only files with the role `source` are read. Test files call mocks, so
   they are not call sites of the app.

## Use

Run it after `acquire`, and again after each `web capture`, `web har` or
`web bundle`. The controller runs it. Roles read `C/endpoints.json`:

- The analyst uses `static_only` endpoints as the list of API calls that no
  recording reached, and asks the observer for a scenario that reaches them.
- The observer plans a capture for each `static_only` endpoint and each
  `unresolved` call site.
- The auditor reads `unresolved`, `unread` and `unknowns` as coverage gaps.

A `static_only` endpoint is an unknown for the stand-in: `standin build`
has no recorded answer for it. A `recorded_only` group is a call that the code
scan did not find: the source has another call shape, or the recording holds
a call of other code.

## Example

```
recreate endpoints --task C --capture C/runs/w-00112233445566aa/capture.json
```

stdout (summary, without `--json`; `artifact` is the absolute path of the
record):

```
{"artifact": "<C>/endpoints.json", "call_sites": 5, "captures": 1, "endpoints": 5,
 "files_read": 1, "paired": 3, "recorded_excluded": 2, "recorded_only": 2,
 "scripts_read": 1, "sites_truncated": false, "static_only": 2,
 "unread": 0, "unresolved": 1}
```

`fetch("/api/items?limit=20")` pairs `exact` with `GET /api/items?limit=20`.
``fetch(`/api/items/${id}`, {method: "PUT"})`` pairs `template` with
`PUT /api/items/7`. `client.delete("/api/items/" + id)` stays `static_only`
when no `DELETE` is recorded. `fetch(path)` is an `unresolved` row.

## Limits

| Limit | Value | When it is reached |
| --- | --- | --- |
| 1 source file or script | 4 MiB | the file is `unread`, reason `too-large` |
| all text read | 128 MiB | later files are `unread`, reason `total-limit` |
| inventory | 64 MiB | refused, exit 2 |
| captures | 16 | refused, exit 2 |
| 1 capture | the stand-in capture limit | refused, exit 2 |
| call sites | 10000 | later sites are dropped, `sites_truncated` true, 1 unknown |
| listed matches or requests | 20 for each endpoint or group | `match_count` and `count` keep the full count |
| a call region and a `${...}` | 600 characters | a longer `${...}` makes the URL `url-not-literal` |

A file with no digest in the inventory is `unread`, reason `no-digest`.

## Not done

- A URL that a helper builds (`url("items", id)`, a constant in another
  file): it is `unresolved`. Constant folding needs a data-flow analysis of
  the language, and a guess would look like a fact.
- GraphQL operations, WebSocket messages, gRPC and server-sent events: the
  shapes are not HTTP request lines. The stand-in already marks a recorded
  WebSocket `unmodeled`.
- Call shapes other than the 4 in rule 1 (for example `new Request(url)`,
  `navigator.sendBeacon`, a form `action`): each one is a new rule with its own
  false positives. The record says so in `unknowns`.
- The texts of a source map (`originals`): they repeat the code of the stored
  script that the scan reads, and their names are paths of the outside source.
- Test files: they call mocks, not the backend.
- Comments and strings in the code are not removed before the scan, so a call
  in a comment is a call site. The tokenizer of the graph is per language and
  does not give string contents.
- A redirect hop of a recorded request is not paired. The first request is.
- No `recreate next` entry, no `SKILL.md` line: the integration task adds them
  (see the requests file of this gap).
