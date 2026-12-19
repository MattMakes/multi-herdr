# Resilience scorecard

Answer each check with yes, no or unknown. A yes earns 1 point. A no or an
unknown earns 0. Report the total as `N/8`.

| # | Check | A yes means |
|---|---|---|
| C1 | Timeouts | Each remote call (HTTP, database, cache, queue, DNS) sets an explicit timeout, capped by the request's end-to-end deadline |
| C2 | Breakers | Calls to critical dependencies go through a circuit breaker |
| C3 | Bulkheads | Each dependency draws from a pool of its own, not one shared pool |
| C4 | Zero-downtime deploys | A release takes no part of the service offline |
| C5 | Readiness health | The readiness check covers the serving prerequisites with bounded checks, and optional dependencies are monitored on their own |
| C6 | Correlated telemetry | Logs carry the trace id, and low-cardinality metrics link to traces by exemplars |
| C7 | Load headroom | The service was load tested beyond its expected peak |
| C8 | Failure practice | The team runs controlled failure experiments or game days |

## Bands

| Score | Band | Meaning |
|---|---|---|
| 7 or 8, with C1 and C3 both yes | Hardened | Calls are bounded, dependencies are isolated, and at most 1 other check is missing |
| 4 to 8, when not Hardened | Partial | Some countermeasures are in place, and gaps remain that one bad dependency can exploit |
| 0 to 3 | Fragile | The service works only while every dependency behaves |

C1 and C3 are the critical controls: without them one slow dependency can
hold every caller thread. A score of 7 with C1 or C3 missing is Partial.
Report each missing critical control on its own line, apart from the
points.

Band choices this skill makes: a score of 3 is Fragile, because fewer than
half the checks pass. A score of 6 is Partial, because 2 gaps still leave a
path for a cascade.

## Unknown checks

When the user's description does not settle a check, write `unknown`, award
no point, and add the question. Examples:

- C1: "Do your database client and HTTP client both set connect and read
  timeouts, or do they rely on library defaults?"
- C7: "What load did the last test reach, compared with the busiest hour in
  production?"

## One fix per failed check

| Check | Fix to propose |
|---|---|
| C1 | Set an end-to-end deadline on each request, and separate connect and read timeouts on each client. Start connect at 1 s and read at 2 to 3 times the measured p99, and cap each call's timeout at the request's remaining budget |
| C2 | Wrap each critical dependency in a breaker: open at 10 failures in 60 s, wait 30 s, then allow 3 trial calls and close when all 3 succeed |
| C3 | Give each dependency its own thread or connection pool, sized at p99 concurrency plus 25 percent, with a reject policy when full. Keep each database pool under the per-instance ceiling in `capacity.md` |
| C4 | Move to rolling or blue-green releases with graceful shutdown and readiness gating |
| C5 | Add a readiness endpoint that checks each serving prerequisite with its own short timeout, and move optional dependencies to their own metrics and alerts |
| C6 | Start trace context at the edge, pass it on every outbound call, write the trace id into every log line, and attach exemplars to latency and error metrics. Put no request or trace id in a metric label |
| C7 | Run a stress test that adds about 10 percent load every 5 minutes until something breaks, and record the breaking point |
| C8 | Plan a first experiment in a test environment, for example the loss of 1 dependency, using `failure-experiments.md` |

## Worked example

Input: an order service sets a request deadline that caps the timeouts on every call, has breakers in front of
both critical dependencies, deploys by rolling update and has a bounded readiness check of its serving
prerequisites. All of its dependencies share 1 thread pool. It has no trace
correlation, it was tested only at the expected peak, and no failure
experiment has ever run against it.

- Pass: C1, C2, C4, C5. Fail: C3, C6, C7, C8.
- Score: 4/8, band Partial. Missing critical control: C3.
- Fixes: separate pools per dependency (C3), trace ids in logs and exemplars on metrics (C6),
  a stress test past peak (C7), a first test-environment experiment (C8).
