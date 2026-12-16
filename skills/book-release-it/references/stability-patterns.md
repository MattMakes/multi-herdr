# Stability countermeasures

All values are starting points. Confirm each one with the user's own
measurements.

## Circuit breaker

States:

- Closed: calls go through, and the breaker counts failures.
- Open: once the failures inside the window reach the threshold, every call
  fails immediately and no remote call is made.
- Half-open: after the recovery wait, a few trial calls go through. If they
  succeed, the breaker closes. If one fails, it opens again.

| Setting | Starting range |
|---|---|
| Failure threshold | 5 to 20 failures |
| Counting window | 30 to 120 s |
| Recovery wait before half-open | 15 to 60 s |
| Trial calls in half-open | 1 to 5 |
| Successes in a row to close | 3 to 5 |

Count as a failure: a timeout, a refused connection, a 5xx reply, and an
open breaker reported by a service further downstream.

Do not count: a 4xx caused by bad client input, a 404, a 429 rate-limit
reply, a business validation error, or a call the caller itself cancelled.

Emit a metric and a log line on every state change. Page a human only if
the breaker remains open longer than a set time. One opening alone is no page.

Worked example: a threshold of 5, and in 1 window the dependency sends back
3 read timeouts, 2 5xx replies, 1 rate-limit reply and 4 not-found replies.
The timeouts and server errors make 5 counted failures, so the breaker
opens. The 4 not-found replies and the rate-limit reply are ignored.

## Timeouts

Set both a connect timeout and a read timeout on each call. Also bound:
write time, how long a pooled connection may sit idle, the whole request
deadline, DNS resolution, and the wait to borrow a connection from a pool.
Never leave the operating system default in place.

| Timeout | Starting range |
|---|---|
| Connect | 0.5 to 2 s |
| Read | 1 to 30 s, depending on the operation |
| Write | 1 to 10 s |
| Idle pooled connection | 30 s to 5 min |
| Pool borrow wait | 0.5 to 2 s |

Rule: timeout = measured p99 latency x 2 to 3, and always less than the
deadline the user is willing to wait. When the rule gives a value at or
above that deadline, report the conflict and pick a value under it.

Deadline propagation: every service takes the time of its own work off
the deadline it received and sends the remainder on. It skips any
downstream call that cannot complete in that remainder.

Worked examples:

- p99 is 400 ms and the user gives up after 1 s. The rule gives 800 to
  1200 ms. Pick a value from 800 ms up to, but not including, 1000 ms, for
  example 900 ms, so the timeout fires before the user gives up.
- A request arrives with 6 s left. The service spends 1.5 s on its own
  work. It forwards a 4.5 s deadline and skips any downstream call
  whose expected time is above 4.5 s.

## Retries

Required parts of a retry policy. Report each missing part as a defect.

1. Exponential backoff: the delay doubles each attempt from a base value.
2. Full jitter: pick a random wait from 0 up to the current delay.
3. A cap of 3 to 5 retries.
4. A fleet-wide retry budget: retries as a share of first-attempt calls,
   measured over a rolling window near 1 min. Once that share passes
   10-20 %, clients make no more retries and fail fast.

Retry: 503 and other temporary unavailability, 429 with a retry-after
delay, connect timeouts, connection resets, and read timeouts on idempotent
operations.

Do not retry: 400 bad input, 401 and 403, 404, validation errors, and read
timeouts on an operation that is not idempotent and has no idempotency key.

Worked example: over the last minute the fleet made 1000 first attempts
and 250 retries, against a 20 percent budget. 250 / 1000 = 25 percent, which
is over budget. Clients make no more retries and fail fast until the ratio falls
under 20 percent.

## Isolation (bulkheads)

From the lightest to the heaviest:

1. A thread pool per dependency.
2. A connection pool per dependency.
3. Separate processes.
4. Separate containers with CPU and memory limits.
5. A wholly separate stack for revenue or compliance paths. Nothing calls
   across its edge synchronously, and it has its own database, cache and
   queue.

Size each pool at the measured p99 concurrency at peak plus 20 to 30
percent. Decide in advance what happens past the limit: reject, or queue
with a bound.

## Resources that grow

Every store that only grows needs a way to shrink:

- Logs: rotate by size and by day, compress old files, keep a fixed number
  of files.
- Database rows: purge or archive old data during low-traffic hours.
- Sessions: a maximum lifetime and an idle lifetime.
- Caches: expiry plus eviction once a memory limit is hit.
- Queues: a maximum depth, a dead-letter queue once a message fails delivery
  a fixed number of times, and an alert when the depth grows without stop.

## Fail fast, restart, shed load

Reject at once, with the matching status code, when: the breaker is open, a
required input is missing, the caller is not authenticated, the rate limit
is exceeded, the deadline has already passed, or a required dependency is
down.

When a process has corrupt state or leaks handles, restart it cleanly. That
requires a fast start-up, a supervisor that restarts it, state stored in an external
store, readiness checks that hold traffic back until start-up ends, and
a restart counter with an alert.

Make readiness report "not ready" when more than 80 percent of the thread
or connection pool is busy, when p99 latency breaks the objective, or when a
dependency it cannot work without is failing. The load balancer then routes to other instances.
