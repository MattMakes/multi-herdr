# Tracing

## Setup

Prefer OpenTelemetry: it is vendor neutral, so the user can change backend
later without touching the code.

- Turn on its automatic instrumentation for HTTP servers and clients, gRPC
  and the common database clients the service uses.
- Start the instrumentation as the installed runtime's instructions say.
  Where it patches libraries through import hooks (for example Python and
  Node), load and start the SDK before the application imports its other
  modules, because a library imported first is not traced.
- Set the service name and version as resource attributes.

Confirm the package names and versions in the user's own environment. This
skill does not install anything.

## Manual spans

Add a manual span only for an internal step that a responder would want to
see on its own, for example "resize image" or "write to object storage".
Do not wrap every function.

Give the span attributes that responders filter on: route template, provider
name, item count, size in bytes, result. Apply the allowlist and redaction
rules of `logging.md`. Put the request id on the span.

## Propagation

Trace context must cross every async boundary, or the trace breaks into
pieces:

- HTTP: inject the context into outbound headers and extract it from
  inbound headers (W3C `traceparent` by default).
- Queues and streams: put the context into the message metadata or headers
  when you publish, and extract it when you consume. Start the consumer span
  as a child or a link of the producer context.
- Background jobs, thread pools, callbacks: carry the context object into
  the task explicitly when the runtime does not do it.

## Sampling

Write the sampling policy down in the code or the service docs. Tell the
user:

- A head sampler decides at the first service. If it drops a trace there,
  no later stage sees it, including any errors that happen later.
- A tail sampler at the collector can keep every error trace, but only if
  every span of a trace reaches the same sampler instance within its
  decision window. With several collector replicas, route spans by trace
  id to 1 sampler (a load-balancing layer in front of the samplers), and
  write down the window: a span that arrives after it misses the decision.
  A head sampler upstream breaks the promise too.
- More traces cost more storage and expose more data. Ask the orchestrator
  for a choice of rates that weighs both.
