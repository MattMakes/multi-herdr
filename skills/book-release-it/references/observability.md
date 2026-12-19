# Observability

## Logs

Structured key-value lines. Each line holds: timestamp, level, service
name, trace id, request id, duration and error details. Never log
secrets or personal data. Write logs asynchronously so a slow disk cannot
block request threads.

## Metrics

- Use counters, gauges and histograms.
- Put the unit in the metric name, for example `request_duration_seconds`.
- Keep label cardinality low: no user id, request id or trace id labels.
  Link a metric to sample traces with exemplars instead.

## Traces

- Carry the trace context forward on every call the service makes to another service.
- Decide which traces to keep after each trace ends (tail sampling): keep
  every trace that ends in an error and 1-10 % of traces from requests that
  succeed.
- With head sampling, the keep decision comes before the outcome is known.
  State that error traces are then kept only at the sampling rate.

## Health endpoints

| Endpoint | Behavior | On failure |
|---|---|---|
| Liveness | Shallow, answers in under 100 ms, checks only that the process responds | The orchestrator restarts the instance |
| Readiness | Checks only the serving prerequisites, each under its own short timeout: start-up is done and each dependency that no request can be served without answers. Lists the outcome per check plus the build version, is never cached, and is rate limited | The instance is taken out of the load balancer but not restarted |

Leave optional dependencies out of readiness. Their failure would pull
every instance at once while the service could still serve in degraded
form. Watch their health with their own metrics and alerts.

## Signals

- Services: RED (rate, errors, duration).
- Resources: USE (utilization, saturation, errors).
- Define SLIs first, then SLOs, then SLAs.

## Error budget

Budget = 1 - SLO, applied to what the SLI counts. For an event-based SLI,
such as request success, apply it to the eligible events in the period. For
a time-based SLI, such as minutes available, apply it to the time in the
period.

| Budget left | Policy |
|---|---|
| 50 percent or more | Ship normally |
| 20 percent up to, but not including, 50 percent | Ship with caution and add monitoring |
| Under 20 percent | Freeze risky releases and spend the time on reliability work |

Boundary choice: exactly 50 percent counts as "ship normally", and exactly
20 percent counts as "ship with caution".

Worked examples:

- Time-based: the SLO is 99.95 % of minutes available across a month of 30
  days. The month has 30 x 24 x 60 = 43200 min. 0.05 % of 43200 gives an
  error budget of 21.6 min. 15 min are spent, which leaves 6.6 min, near
  31 % of the total budget. Policy: ship with caution and add monitoring.
- Event-based: the SLO is 99.9 % of requests succeed, and the month had
  2000000 eligible requests. 0.1 % of 2000000 gives a budget of 2000 failed
  requests, however the traffic was spread over the month.

## Alerts and dashboards

- Alert on symptoms that users feel, not on every internal cause.
- Use 3 severities, for example page, ticket and informational.
- Link each alert to a runbook.
- Group related alerts so one incident gives one notification.
- A dashboard shows overall health within 5 s of a glance and marks each
  deployment on its graphs.
