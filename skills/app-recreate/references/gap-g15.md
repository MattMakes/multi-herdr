# Withheld writes of the stand-in (gap G-15)

## Design

- Command: `recreate standin build`. No new command, flag or file.
- Inputs: the same as before: redacted web captures and scenario records on
  `C`, each read through `authority.trusted`.
- Record: the list `coverage.withheld` of the stand-in bundle. The bundle is
  the draft `D/standin/bundle.json`, or `C/standin/rejected-bundle.json` when
  the leakage scan has findings. The build report on stdout holds the same
  `coverage`, so it holds the same list. `standin publish` copies the bundle,
  with the list, to `K/standin/bundle.json` after the sanitizer and the scan.
- 1 entry for each endpoint with the method `POST`, `PUT`, `PATCH` or
  `DELETE` whose mode is not `stateful`. Fields:
  - `endpoint`, `origin`, `method`, `template`: the endpoint, as in
    `coverage.endpoints`.
  - `reason`: `no-observation`, `unconfirmed`, `side-effect`,
    `contradicted` or `other`.
  - `cause`: a fixed code that selects the hint (table below).
  - `hint`: a fixed sentence that says what to record again.
- Nothing of the outside app enters an entry that `coverage.endpoints` does
  not already hold: the hint is fixed text of this skill, and the schema
  accepts only those sentences.
- Exit codes: unchanged. 0 the draft is written, 1 leak findings, 2 refusal.
- Limits: unchanged. 64 MiB for each capture, the reader limit for the
  bundle. The list has at most 1 entry for each endpoint.

## Rules

A write is 1 recorded exchange of a write method. Its window is the part of
its scenario after it and before the next write to the same record.

| cause | reason | rule |
| --- | --- | --- |
| `unusable` | other | the endpoint has no usable exchange (its mode is `unmodeled`) |
| `contradicted` | contradicted | a read in the window shows the opposite: a read of the item path gives 404 or 410 after a create or an update, a read shows the record after a delete, or a read shows a sent field with another value after an update |
| `side-effect` | side-effect | after a successful write and before the next successful write of the scenario, a GET of another path gives another body than the last GET of that path before the write |
| `replay-mismatch` | other | the replay of the built model did not give the recorded response, so the build dropped the resource |
| `no-id-key` | other | no response of the resource has an id field |
| `mixed-shape` | other | the list responses of the resource have 2 shapes |
| `mixed-status` | other | 1 operation of the resource answers with 2 success statuses |
| `unknown-state` | other | a write or a read names a record that the recording never showed |
| `create-existing` | other | a create returns no id, or the id of a record that exists |
| `error-branch` | other | a create fails, or a write or a read of a present record fails |
| `not-shown` | unconfirmed | reads in the window show the record, but not the effect of the write |
| `no-change` | unconfirmed | an update sends only the values that the record already holds |
| `no-observation` | no-observation | no read in the window shows the record |
| `failed` | other | every recorded exchange of the endpoint failed (status 400 or more) |
| `queried` | other | every usable exchange of the endpoint has a query string |
| `no-collection` | other | the path is not a collection, and not an item path that ends in an id |

- The endpoint takes the first row, in table order, that it meets. A
  resource cause (`replay-mismatch` to `error-branch`) applies to each write
  endpoint of the resource, and then no write of the resource gets a row
  from `not-shown` to `failed`. "Another path" is a template other than the
  endpoint, its collection and its item path.
- Example: `POST /api/notes` returns `{"id": 4}` and the scenario ends.
  Cause `no-observation`. Counterexample: a later `GET /api/notes/4` returns
  the record. The write is confirmed and `stateful`.
- A write endpoint with 1 contradicted write is not `stateful`, even when
  another write of it is confirmed. Before this change it was `stateful`.
  When later reads of the resource depend on that write, the replay check
  then drops the resource, and its other write endpoints get
  `replay-mismatch`.
- A bundle check refuses a `withheld` list that lacks a withheld write
  endpoint, repeats one, names a `stateful` or an unknown endpoint, or pairs
  a cause with another reason or hint. A bundle without the list passes.

## Use

1. The operator runs `recreate standin build --task C --capture <capture>`
   (or `--scenario`).
2. The analyst or the operator reads `coverage.withheld` in the report.
   Each `hint` says what to record again with `recreate web`.
3. The operator records the flow again and builds again. The list gets
   shorter as writes are confirmed.

Example entry:

```json
{"endpoint": "e2", "origin": "origin-1", "method": "POST", "template": "/api/notes",
 "reason": "no-observation", "cause": "no-observation",
 "hint": "no later read shows the record; record a read of the item path or of the collection after the write"}
```

## Limits

- The side-effect rule compares whole response bodies. A body that changes
  on each read (a clock, a counter) marks the last write before it with
  `side-effect`.
- A list read that does not hold a created record is `not-shown`, not
  `contradicted`, because the list can be 1 page.
- The rules see only the recorded exchanges. The cause names the first rule
  that matches, not every rule.

## Not done

- No write clock: the stand-in does not order state by recorded time. The
  gap asks for it, but the replay serves 1 scenario at a time in order, and
  this task changes no serving code.
- A side effect is not modeled. It is only a reason: modeling it needs a
  rule that links 2 resources, and 1 recording does not show the rule.
- A confirmed write with a side effect stays `stateful` and is not listed.
  The other path then replays its recorded responses.
- `standin build` prints no summary line for the list on stderr.
  `cmd_standin.py` belongs to another task; the requests file holds the line.
