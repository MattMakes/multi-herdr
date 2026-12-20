# Declared API contracts

`recreate contracts --task C [--json]` reads the API contracts that the
repository declares: OpenAPI 3.x documents in JSON and GraphQL SDL files. It
lists their operations without contacting a server, and proposes capability
rules for `recreate curate`.

## Design

Inputs, each read through `authority.check`:

- `C/inventory.json`: the files of the quarantine, with their SHA-256.
- `C/capabilities.json`: the capability ids that a proposal can name.
- The quarantine files that the inventory lists. A file whose bytes differ
  from its inventory record refuses the command.

Candidates:

- OpenAPI JSON: a `.json` file that parses to 1 object with a key `openapi`
  whose value starts with `3.`. A `swagger` key gives status `not_read`.
- OpenAPI YAML: a `.yaml` or `.yml` file with a line `openapi: 3.` at
  column 0. Status `not_read`: no YAML reader exists.
- GraphQL SDL: a `.graphql`, `.graphqls` or `.gql` file.

Records, both on C and both recorded in A with `authority.record`:

- `C/contracts.json` (schema `contracts`): `documents` (path, kind, format,
  status, reason), `openapi.operations` (document, method, path,
  operation_id, group, group_source, parameters, unresolved_refs,
  request_body, responses), `graphql` (roots, operations with kind, name and
  arguments, types with kind and name), `groups` (each OpenAPI group, its
  operation count and its matched capability), `proposals`, `limits`,
  `truncated`, `unknowns`.
- `C/contracts-edits.json` (schema `capability-edits`): 1 `rules` edit for
  each capability that an OpenAPI group matches. It is absent when no group
  matches. A run with no match deletes the file of an earlier run.

Rules:

- The group of an operation is its first tag. With no tag, it is the first
  path segment that is not a `{parameter}`. With neither, it is `root`.
- A group matches a capability when the group, in id form (lowercase, each
  run of other characters as `-`), equals the capability id (`exact`). With
  no exact match, a capability id that ends with `-<group>` matches
  (`suffix`). 2 or more suffix matches are `ambiguous`: no proposal, 1
  unknown. No match is `none`: no proposal, 1 unknown.
- Parameters merge the path item and the operation; the operation wins on
  the same `name` and `in`. A local `$ref` (`#/...`) resolves up to 8 hops.
  Another `$ref` goes to `unresolved_refs` and to the unknowns.
- GraphQL roots are `Query`, `Mutation` and `Subscription`, or the names
  that a `schema { ... }` block sets. `extend type` adds fields.

Exit codes: 0 written, 1 internal error (a record fails its schema), 2
refused (no inventory or capability list, a record that differs from its
entry in A, a quarantine file that changed).

Limits: 4 MiB for each document, 256 documents, 10000 entries in each list
(OpenAPI operations, GraphQL operations, GraphQL types), JSON depth 64
(`app_scan.require_shallow`), GraphQL bracket depth 64. A document over a
limit gets status `not_read` or `damaged`. A list cut at a limit sets
`truncated` and 1 unknown.

Not done: Swagger 2.0, OpenAPI YAML, external `$ref`, `webhooks`,
`callbacks`, security schemes, request and response schemas, GraphQL
proposals. The section "Not done" gives the reasons.

## Use

Run it after `recreate capabilities` and before `recreate graph`. It reads
only C and the quarantine. It needs no role and no network.

1. The controller runs `recreate contracts --task C`. stdout is a summary
   with counts only. `--json` prints the whole record.
2. The analyst reads `C/contracts.json` and `C/contracts-edits.json`. The
   proposals are a draft: each `rules` edit replaces the behaviors of its
   capability. The analyst removes or corrects an edit before use.
3. The controller runs `recreate curate --task C --edits
   C/contracts-edits.json`, then `recreate graph --task C` again.

A damaged document does not stop the command. It gets status `damaged` and 1
unknown, and the other documents are read. The command fails closed only on
its inputs: a changed quarantine file, inventory or capability list.

## Example

A quarantine holds `api/openapi.json` with `GET /pets` (tag `pets`, query
parameter `limit`, response `200`). The capability list holds `pets`.
`C/contracts.json` lists the operation with `group` `pets`, `group_source`
`tag`, and the group row `{"group": "pets", "operations": 1, "match":
"exact", "capability_id": "pets"}`. `C/contracts-edits.json` holds 1 `rules`
edit for `pets` with the behavior "Given the declared operation GET /pets,
when a client calls it, then the service answers with a declared status:
200." and the acceptance criterion "GET /pets accepts the declared parameters
limit (query) and answers only the declared statuses 200."

stdout:

```
{
  "artifact": "<C>/contracts.json",
  "documents": 1,
  "edits": "<C>/contracts-edits.json",
  "graphql_operations": 0,
  ...
}
```

## Not done

- Swagger 2.0 documents: listed as `not_read`. The task asks for 3.x, and
  2.0 has another shape (`parameters` in the body, no `requestBody`).
- OpenAPI YAML: listed as `not_read`. A safe reader for the YAML subset of
  OpenAPI (anchors, flow style, block scalars) is larger than this task. A
  YAML reader written without a full test suite would give wrong operations
  that look like facts.
- External `$ref` (another file or a URL): the value goes to
  `unresolved_refs`. A file reference could be resolved in the quarantine;
  it is left for a later task. A URL needs the network, which is refused.
- `webhooks` (3.1) and `callbacks`: not listed. They describe calls that the
  service makes, not operations that it serves.
- Security schemes, request and response schemas: not listed. The record
  holds the operation surface only; a schema copy would move more text of
  the outside app into the proposals.
- GraphQL proposals: no edits. SDL has no tags and no path, so a group of
  fields has no name that matches a capability without a guess.
- GraphQL fields of interfaces and input types: types only, no fields.
- A response code is the key as written; `2XX` ranges are not expanded.
