# Guidance for adding production telemetry to new code

Spec `spec-telemetry-instrumentation-guide` for the skill `observability-and-instrumentation`.

A guidance-only skill. It helps an agent add logs, metrics, traces and alerts to code so that an operator can explain live behavior from emitted data alone. It starts from the questions an on-call responder would ask, maps each question to a signal type, applies rules for each signal, and ends with a check of the telemetry output in a staging environment.

## Purpose

Make a service diagnosable in production by adding structured logs, bounded metrics, distributed traces and symptom-based alerts while the feature is built, and by proving that this telemetry works before release.

## Triggers

- The user asks to add or improve logging in a service.
- The user asks to add metrics, dashboards or latency measurement.
- The user asks to add distributed tracing or context propagation.
- The user asks to create, tune or review alert rules.
- The user asks for a review of the instrumentation of a change that adds network calls, retries or queues.
- The user reports that a past production incident was slow to diagnose because data was missing.

## Outputs

- A short written list of on-call questions for the feature.
- Instrumentation code or review comments for logs, metrics, traces and alerts.
- A completed acceptance checklist with evidence from a staging run, plus a list of boundaries that were not tested.

## Capabilities

- reads: Source files of the user's project that the skill instruments or reviews.
- writes: Instrumentation code in the user's project, after the user asks for it.

## Public contract

- constant `x-request-id`: HTTP header that carries the request correlation identifier in and out of the service.
- type `OpenTelemetry`: Vendor-neutral standard and SDK for traces and metrics that the skill recommends.
- type `Prometheus histogram`: One common metrics backend type that the skill may use as an example. It is not required.

## Behaviors

- b1. Given A feature or service that needs telemetry., when The skill begins its work., then It first writes 2 to 4 concrete questions that a responder will ask about the feature. Each signal that it adds later must serve at least 1 of these questions. When no questions can be named, it stops and asks the user to clarify what success looks like, instead of adding broad logging.
- b2. Given A list of on-call questions., when The skill selects signals., then It picks a log for questions about 1 specific event, a metric for questions about counts or speed in aggregate, and a trace for questions about where time is spent across services. It explains the choice: metrics detect that a problem exists, traces locate it, logs explain its cause.
- b3. Given Code that emits log output., when The skill writes or reviews a log call., then It emits 1 JSON object per event, with a stable snake_case event name and separate machine-readable fields. It rejects messages that embed values into a sentence string.
- b4. Given A choice of log level., when The skill assigns a severity., then It uses 4 levels. Error means a broken guarantee that may need a human. Warn means a degraded path that recovered, such as a retry or a fallback. Info means a notable business event. Debug means diagnostic detail, which stays off in production unless someone turns it on.
- b5. Given A request enters the system at its edge., when The skill adds request correlation., then It accepts a caller-supplied request identifier only when it is a short token of letters, digits, hyphens and underscores, at most 64 characters long. Otherwise it creates a fresh random UUID. It binds the identifier to every log line, every span and every outgoing call, and it returns the identifier in the response header.
- b6. Given Data that could reach a log, a span or a metric., when The skill chooses what to record., then It records only fields on an explicit allowlist. It never records secrets, tokens, passwords, complete personal data or whole request bodies, and it checks redaction inside nested error objects and request paths.
- b7. Given A request-driven endpoint or an outbound dependency., when The skill adds metrics., then It measures request rate, error rate and a latency histogram for each one. For a resource such as a queue, a connection pool or a host, it measures utilization, saturation and errors instead.
- b8. Given A metric with labels., when The skill defines the label set., then It allows only labels whose values come from a small fixed set, for example a route template, a status class such as 5xx, or a provider name. It refuses user identifiers, email addresses, request identifiers, raw URLs and error message text as labels, and it moves those values to logs or traces.
- b9. Given A latency measurement., when The skill reports or alerts on speed., then It uses a histogram and reads the 50th, 95th and 99th percentiles together with the sample count. It does not rely on a mean by itself.
- b10. Given A service that calls other services., when The skill adds tracing., then It prefers the vendor-neutral OpenTelemetry SDK with automatic instrumentation for HTTP, gRPC and common database clients, loaded before other modules. It adds manual spans only for meaningful internal steps, with attributes that responders filter on. It carries trace context across every async hop, including HTTP headers and queue message metadata.
- b11. Given A tracing setup., when The skill picks a sampling policy., then It writes the policy down. It warns that a head sampler upstream can drop error traces before any tail sampler sees them, so a policy that keeps all errors works only when every error trace reaches the collector intact. It asks the user to weigh storage cost and data exposure.
- b12. Given A request to create an alert., when The skill designs the alert., then It pages on symptoms that users feel, such as error rate, tail latency or queue age, and sends causes such as CPU or disk use to dashboards. It allows a cause-based alert only when it predicts an imminent failure that someone can act on.
- b13. Given Any new alert., when The skill finalizes the alert., then The alert must lead to an action, link to a short runbook, and use a threshold and a duration taken from the service objective or from past data. It uses exactly 2 severities: page for urgent user impact and ticket for slower degradation. It removes an alert whose only response is to ignore it.
- b14. Given Finished instrumentation., when The skill verifies the work., then In an authorized staging environment it forces an error and finds it by request identifier, sends test traffic and inspects the new metric series and labels, follows 1 request across services with no broken spans, and fires each new alert once to an approved test destination. Afterwards it restores any threshold that it changed.
- b15. Given The verification step is complete., when The skill reports the result., then It fills an acceptance checklist, attaches the evidence it saw, and lists every boundary that it did not test, before it calls the work done.
- b16. Given A request to diagnose a live failure, profile slow code or plan launch-day monitoring., when The skill sees the request., then It states that these tasks are outside its scope. If the host has a skill for debugging, performance work or release monitoring, it suggests that skill. Otherwise it gives no routing name.

## Errors

- When the user cannot state what the feature must achieve, the skill does not instrument. It asks for the on-call questions first.
- When no authorized staging environment exists, the skill does not test against production. It records the verification as not done and lists the gap.
- When a proposed metric label has an open-ended set of values, the skill rejects the label and proposes a log field or a span attribute.
- When an alert has no clear action, the skill recommends that the user drop it instead of adding it.
- When telemetry would send private data to an outside backend, the skill stops and asks the user for authorization.

## Invariants

- Every signal that the skill adds traces back to a named on-call question.
- No log line, span attribute or metric label holds a secret, a credential or unredacted personal data.
- Every log line carries the request correlation identifier.
- Metric label sets are bounded.
- Alerts use only 2 severities.
- The skill gives advice and writes instrumentation code only. It runs no commands on production systems and fetches nothing from the network.
- Examples in the skill are illustrations. The skill tells the user to confirm commands, dependencies and backend behavior in their own environment and to get approval before a costly or destructive action.

## Test scenarios

- t1. The user asks for logging on a new file upload endpoint. Expected: The skill first lists questions such as the share of uploads that fail and why, and how long storage writes take. Then it proposes JSON log events, such as an event for a rejected avatar upload, with fields for size in bytes, content type and reason, plus the request identifier.
- t2. A review finds a high-cardinality label. Expected: The skill flags the customer email label as unbounded, proposes removing it and logging it only in redacted form, and suggests replacing status with a status class.
- t3. A caller sends a malformed request identifier. Expected: The guidance rejects the supplied value, creates a new UUID, binds it to the request logger and echoes it in the response.
- t4. The user proposes a cause-based page. Expected: The skill suggests a dashboard panel or a ticket for the memory level, and proposes a page on a user-facing symptom such as job queue age above an agreed limit, with a runbook link.
- t5. The user asks for help with an outage that is happening now. Expected: The skill says that live diagnosis is outside its scope and points to a debugging skill only if the host has one.
- t6. The user asks to finish without a staging check. Expected: The skill asks for a staging run that follows 1 request across services. If none is possible, it reports the trace check as untested.

## Open questions

- The mitigation plan has no SUP or OPQ entry for this skill. AUD-07 asks for a narrower trigger, and this spec narrows it to telemetry requests. AUD-08 asks to drop fixed routing names and the critical risk label, and behavior b16 makes routing conditional. The writer must choose a risk label suited to guidance-only content.
- The source shows its examples in 1 language and 1 web framework. It is not clear whether the rewrite must give examples in other languages.
- The source gives no fixed numbers for alert thresholds beyond illustrations. The writer must choose its own example values.
