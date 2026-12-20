# Metrics

## What to measure

For things driven by requests (an endpoint, or a call to a dependency):

- rate: requests per second,
- errors: failed requests per second, or failed as a share of all,
- duration: a latency histogram.

For resources (a queue, a connection pool, a host, a disk):

- utilization: how busy it is, as a share of capacity,
- saturation: work waiting, for example queue depth or the age of the
  oldest message,
- errors: failed operations on the resource.

Each metric must answer one of the on-call questions from step 1 of the
workflow. If it answers none, do not add it.

## Labels

A label is allowed only if its values come from a small set known in
advance. Good labels:

- the route template (`/avatars/{id}`), not the raw URL,
- the status class (`2xx`, `4xx`, `5xx`), not each status code, when the
  code detail is not needed,
- the name of a downstream provider,
- the method or operation name.

Refuse these as labels:

- user ids, account ids, customer email addresses,
- request ids or trace ids,
- raw URLs or query strings,
- error message text.

Every distinct label value combination becomes a separate time series.
An open-ended label can create millions of series, which slows queries and
raises cost. Record such values on log events or as span attributes
instead, redacted when they are personal.

## Latency

Record latency in a histogram, for example a Prometheus histogram. A
Prometheus backend is one option, not a requirement.

When you report or alert on speed, read p50, p95 and p99 together with the
number of samples. A mean alone hides the slow tail: 99 fast requests and 1
very slow request can average to a value no user saw. A percentile from a
handful of samples is noise, so always state the count.

Pick bucket bounds that bracket the objective. Illustration for a service
with a 300 ms target: 0.025, 0.05, 0.1, 0.2, 0.3, 0.5, 1, 2.5, 5 seconds.

## Naming

- use a unit suffix: `_seconds`, `_bytes`, `_total` for counters,
- keep names stable across releases,
- one metric per meaning; do not encode a label into the metric name.
