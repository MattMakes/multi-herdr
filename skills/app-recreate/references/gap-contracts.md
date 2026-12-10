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
  run of other characters as `-`), equals the capability id or is its last
  `-` part. 2 or more matches are `ambiguous`: no proposal, 1 unknown.
- Parameters merge the path item and the operation; the operation wins on
  the same `name` and `in`. A local `$ref` (`#/...`) resolves up to 8 hops.
  Another `$ref` goes to `unresolved_refs` and to the unknowns.
- GraphQL roots are `Query`, `Mutation` and `Subscription`, or the names
  that a `schema { ... }` block sets. `extend type` adds fields.

Exit codes: 0 written, 1 internal error (a record fails its schema), 2
refused (no inventory or capability list, a record that differs from its
entry in A, a quarantine file that changed).

Limits: 4 MiB for each document, 256 documents, 10000 operations, JSON depth
64 (`app_scan.require_shallow`), GraphQL brace depth 64. A document over a
limit gets status `not_read` or `damaged`. A list cut at a limit sets
`truncated` and 1 unknown.

Not done: Swagger 2.0, OpenAPI YAML, external `$ref`, `webhooks`,
`callbacks`, security schemes, request and response schemas, GraphQL
proposals. The section "Not done" gives the reasons.
