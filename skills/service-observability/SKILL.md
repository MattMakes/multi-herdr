---
name: service-observability
description: Use when a backend service needs logging, metrics, dashboards, latency tracking, tracing, trace propagation or alert rules added, improved or reviewed; when code that adds outbound calls, retry logic or queues needs an instrumentation review; or when an earlier incident took long to explain because telemetry was missing. Covers JSON logs, bounded metric labels, OpenTelemetry traces, symptom alerts and a staging check. For services only - `observability` is the Apple platform skill.
---

# Service observability

Goal: after a release, an on-call engineer can explain what the service did
using only the data it emitted. You get there by deciding what that engineer
will need to know, adding only the signals that answer it, and checking the
output in staging before anyone calls the work finished.

The skill's output is advice plus telemetry code inside the user's
repository. It never executes anything on production machines and never
downloads anything. Treat each code sample here as an illustration. Tell the
user to check commands, libraries and how their backend behaves on their own
setup, and to get sign-off before any step that costs money or destroys
data.

## Out of scope

Three kinds of request belong elsewhere:

- finding the cause of a failure that is happening now,
- profiling slow code,
- planning monitoring for a launch day.

Say plainly that the request is outside this skill. If the host offers a
skill that covers debugging, profiling or launch monitoring, suggest it by
the name the host shows. If the host lists none, do not invent a name.

## Workflow

### 1. Write the on-call questions first

Before touching code, write 2 to 4 specific questions a responder would ask
about this feature during an incident. Good questions name a quantity or an
event, for example "what share of uploads fail, and for which reason?" or
"how long does the storage write take at the slow end?".

Every signal you add later has to answer one or more of these questions.
Note the question next to the signal in your summary.

If you cannot name any question because the purpose of the feature is
unclear, stop. Ask the orchestrator what success looks like for the feature. Do not
fall back to logging everything.

### 2. Pick a signal type per question

| Question shape | Signal |
| --- | --- |
| What happened in one particular event? | log |
| How many, how often, how fast, over many events? | metric |
| Where along a call chain across services did the time go? | trace |

Tell the user the reason: a metric shows that something is wrong, a trace
shows where, and a log shows why. Detail is in the reference files below.

### 3. Logs

Read `references/logging.md`. In short:

- one JSON object per event, a fixed snake_case event name, values in their
  own fields and never interpolated into a sentence,
- 4 levels: error, warn, info, debug, with debug off in production by
  default,
- every line in request scope carries the request id; startup and
  scheduled work carry a job id where there is one,
- only allowlisted fields per event, which cannot overwrite `event`,
  `level` or `ts`, with redaction checked in nested errors and in URL paths.

### 4. Request correlation

At the public edge, generate a new random UUID for each request. Accept an
inbound `x-request-id` only from authenticated infrastructure inside the
boundary, and only if it is 1 to 64 characters drawn from letters, digits,
`-` and `_`. Attach the id to the request logger and to each span, forward
it only to services inside the approved boundary, and send it back in the
`x-request-id` response header. Details: `references/logging.md`, section
"Request id".

### 5. Metrics

Read `references/metrics.md`. In short:

- per endpoint and per downstream dependency: throughput, failures and
  duration as a histogram,
- for each resource (queue, pool, host): utilization, saturation, errors,
- labels only from small fixed sets; values that are open-ended move to log
  fields or span attributes,
- latency is read as p50, p95 and p99 with the sample count, never as a
  mean alone.

### 6. Traces

Read `references/tracing.md`. In short: prefer OpenTelemetry and switch on
its auto-instrumentation for HTTP, gRPC and the usual database drivers,
started as the installed runtime's instructions say (before the
application's imports where it patches libraries at import). Add manual spans only
for internal steps a responder would filter on. Propagate context over every
async boundary, including queue message metadata. Write the sampling policy
down and raise the head-sampling risk with the user.

### 7. Alerts

Read `references/alerting.md`. In short: page on what users feel (error
rate, tail latency, queue age). Put underlying causes like processor load or
free disk space on dashboards, unless the cause signals a near-term outage
that a person can prevent. Every alert has an action, a runbook link, and a
threshold and window derived from the objective or from historical
behavior. Use only 2 severities: `page` and `ticket`. Recommend deleting any
alert that people only ignore.

### 8. Prove it in staging

Read `references/staging-check.md`. The user or their tooling runs these
steps in a staging environment the user has authorized. You describe them
and collect the evidence the user authorizes:

- cause an error on purpose and look it up by its request id,
- send a valid client `x-request-id` and confirm the response replaces it,
- send test traffic and inspect each new series and its labels,
- trace one request through every service it touches and confirm the trace
  is complete,
- trigger every new alert a single time, delivered to a test target the
  user approved,
- send canary secret and email values, each field with its own benign
  marker, confirm each marker reached every sink, and find no canary.

Every threshold lowered for the test is put back.

If there is no authorized staging environment, do not use production.
Record each item as not done, list it as a gap, and go on to the report.

### 9. Report

Fill the acceptance checklist in `references/staging-check.md`. Attach what
was observed for each item. List every boundary not tested. Say the work is
done only when every in-scope item passed with evidence. Otherwise report it
as incomplete and name each failed or untested item. "It compiles" is not
evidence that telemetry works.

## Stop and ask

Send each question below to the orchestrator as a message.

- The feature goal is unclear: ask for the on-call questions, do not
  instrument.
- The telemetry backend is run by a third party and the data could include
  personal information: pause and get explicit permission.
- A label someone proposes can take unlimited values: refuse it and suggest
  a log field or span attribute in its place.
- Nobody can say what a responder would do when an alert fires: advise
  against adding it.
- Sampling choices: ask for a balance of retention cost against the
  amount of data that leaves the service.

## Rules that always hold

- Each signal points to one of the written on-call questions.
- Logs, spans and metric labels never contain secrets, credentials or
  personal data in clear form.
- Each log line in request scope has the request id.
- Each metric has a bounded label set.
- Alerts have exactly 2 severities.

## What this skill touches

- Network hosts: none. The skill fetches nothing.
- Reads: the project source the user wants instrumented or reviewed, to
  find where signals belong.
- Writes: telemetry code in that project, only once the user has requested
  it.
- Programs run: none. Staging checks are steps the user or their tooling
  performs. The skill describes them and records the evidence.

## References

- `references/logging.md`: event shape, levels, request id, redaction.
- `references/metrics.md`: rate, errors, duration, resources, labels,
  histograms.
- `references/tracing.md`: OpenTelemetry setup, manual spans, propagation,
  sampling.
- `references/alerting.md`: symptoms versus causes, alert checklist,
  severities.
- `references/staging-check.md`: verification steps and the acceptance
  checklist.
- `references/worked-examples.md`: 6 short cases that show the workflow.
