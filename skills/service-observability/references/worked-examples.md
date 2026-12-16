# Worked examples

## 1. Logging for an upload route

Request: logging for the avatar upload route of a photo service.

Questions first:

- What share of avatar uploads fail, and for which reasons?
- How long does the write to storage take at p95 and p99?
- Which content types and sizes do users send?

Then the events:

- `avatar_upload_rejected` (warn or info): `request_id`, `size_bytes`,
  `content_type`, `reason` (`too_large`, `unsupported_type`, ...).
- `avatar_upload_stored` (info): `request_id`, `size_bytes`,
  `content_type`, `storage_ms`.
- `avatar_storage_failed` (error): `request_id`, `provider`,
  `error_type`.

The second question also gets a latency histogram for the storage call,
labelled by provider only.

## 2. A label with too many values

Review finding: a search metric has the labels endpoint, customer email and
status code.

- Customer email is unbounded and personal. Remove it. If it is needed for
  diagnosis, log it in redacted form (for example the domain only) on the
  request log line.
- Replace the status code with a status class (`2xx`, `4xx`, `5xx`) unless
  someone needs each code.
- Keep the endpoint, as a route template.

## 3. A bad request id

A public client sends an `x-request-id` of 200 characters with spaces and
semicolons. The edge adopts no client value, so it discards it whatever its
shape, generates a new UUID, attaches the new id to the logger scoped to
this request and to the span, and returns it in the `x-request-id` response
header.

## 4. A page on memory

Request: alert the on-call team by page whenever a worker host passes 80 %
memory use.

Answer: memory level is a cause. Show it as a panel on the dashboard, or
open a ticket when it keeps rising. Page on a symptom instead, for example
the oldest job in the work queue being older than the agreed limit for 10
minutes, with a runbook link that says what to check and what to scale.

## 5. A live outage

Request: checkout is failing at this moment, work out the reason.

Answer: diagnosing a live failure is outside this skill. If the host has a
debugging skill, suggest it. If not, say so and give no routing name.

## 6. Done without staging

Request: the trace code builds without errors, so close the ticket.

Answer: ask for a staging session in which one request is traced through
every service. If that cannot happen, report the trace check as not tested
in the acceptance checklist and list it as an open boundary.
