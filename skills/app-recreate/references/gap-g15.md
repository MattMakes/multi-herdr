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

## Not done (design)

- No write clock: the stand-in does not order state by recorded time.
- A side effect is not modeled. It is only a reason.
