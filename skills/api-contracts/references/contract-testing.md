# Contract testing and compatible change

Load this at step 10 (evolve compatibly) and step 11 (test the contract). It classifies each change to a published contract, checks every pair of versions that can run at the same time, and names the tests that keep the contract.

## 1. Classify each change

A change is breaking when 1 existing consumer, unchanged, can fail or behave differently after it. Request and response go in opposite directions: the provider must accept every old request, and every old consumer must accept the new response.

### Breaking

- [ ] A field, endpoint, method, header, query parameter or message type is removed or renamed.
- [ ] A type, format, unit or precision changes: a number becomes a string, a date format changes, cents become a decimal amount, an ID format changes.
- [ ] Null and absent change meaning, or a field that was always present can now be absent.
- [ ] A request field becomes required, or a new required request field is added.
- [ ] Validation on existing input becomes stricter: a shorter maximum, a new pattern, a value that was accepted is now rejected.
- [ ] A response gets a new value in a closed set (an enum, a status, a union variant) that a consumer handles exhaustively.
- [ ] A default value or a default sort order changes.
- [ ] A status code, an error code or an error kind changes, for example retryable becomes caller mistake.
- [ ] The meaning changes and the shape stays: a total that was gross is now net, a timestamp that was local is now UTC.
- [ ] Pagination changes style, or the maximum page size goes down.
- [ ] An idempotency, ordering, delivery or read-after-write guarantee becomes weaker.
- [ ] The call needs a new permission or scope.
- [ ] In a binary schema: a field number or tag changes, or a removed number is used again.

### Compatible

- [ ] A new optional request field whose default keeps the old behavior.
- [ ] A new response field, when every consumer ignores unknown fields. Prove this with the test in section 3; do not assume it.
- [ ] A new endpoint, method or message type.
- [ ] Validation becomes looser.
- [ ] A new accepted value in a request enum.
- [ ] A deprecation notice on a field or endpoint that still works.

A change that is in both lists for different consumers is breaking. Name the consumers that it breaks.

## 2. The wire-compatibility matrix

Providers and consumers deploy at different times, and a rollback brings an old version back. Every pair of versions that can be live at the same time must work. Fill this matrix for each change:

| | Old provider | New provider |
|---|---|---|
| **Old consumer** | the baseline: it works today | must pass: the new provider is backward compatible |
| **New consumer** | must pass when the consumer can deploy first, or the provider can roll back | the target |

Write each cell as pass or fail, with the test that shows it. Then read the result:

- Every cell passes: ship in any order.
- Only new consumer with old provider fails: deploy the provider first, and do not roll the provider back after a consumer has shipped. Write this order in the PR.
- Old consumer with new provider fails: the change is breaking. Use the expand, migrate, contract order of step 10: add the new shape beside the old one, move each consumer, confirm that the old shape has no traffic, then remove it.

For messages and events, add 2 more rows. Stored messages outlive the code that wrote them:

| Case | Must pass |
|---|---|
| A new consumer reads a message that the old producer wrote and that waits in a queue, a log or a retry store | yes |
| A consumer replays an archive or a dead-letter queue that holds messages of every past version | yes, for each version still stored |

## 3. Tests that keep the contract

Use the test tools that the repository already has. Add only what is missing:

- **Schema diff in CI.** Compare the published contract file (OpenAPI, protobuf, JSON Schema, GraphQL SDL) with the version of the last release. A breaking item from section 1 fails the build unless the PR names it and its migration.
- **Consumer-driven contract tests.** Each consumer records the requests it sends and the response fields it reads. The provider build runs those records against itself. A provider change that breaks a consumer fails in the provider's build, before deploy.
- **Golden payloads.** Keep 1 recorded request and response, or 1 message, for each version that is live or stored. New code must parse each old payload. Where the old code still builds, run it on the new payload too.
- **Tolerant reader test.** Give each consumer a payload with 1 unknown field and 1 unknown enum value. It must keep working, or fail in the way that the contract states.
- **Provider state.** A contract test sets up the state that it needs (the resource exists, the caller lacks the permission) by a named setup step, not by data that another test left behind.

## 4. Report

For each change to a published contract, report:

- the change and its class (compatible, or breaking with the consumers it breaks);
- the matrix, with the test for each cell;
- the deploy order;
- the migration steps and how you will confirm that the old shape has no traffic.
