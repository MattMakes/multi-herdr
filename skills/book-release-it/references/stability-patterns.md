# Stability countermeasures

All values are starting points. Confirm each one with the user's own
measurements.

## Circuit breaker

States:

- Closed: calls go through, and the breaker counts failures.
- Open: once the failures inside the window reach the threshold, every call
  fails immediately and no remote call is made.
- Half-open: after the recovery wait, the breaker admits T trial calls, at
  most T in flight at once, and fails every other call at once. When all T
  succeed, it closes. When one fails, it opens again and restarts the
  recovery wait.

| Setting | Starting range |
|---|---|
| Failure threshold | 5 to 20 failures |
| Counting window | 30 to 120 s |
| Recovery wait before half-open | 15 to 60 s |
| Trial calls T in half-open, which is also the successes needed to close | 1 to 5 |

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

Deadline propagation: every service sends on an absolute deadline, or a
remaining budget computed from all time elapsed since the request arrived:
queue wait, earlier calls and its own work. It skips any downstream call
that cannot complete in that remainder, and cancels its work when the
budget runs out.

Worked examples:

- p99 is 400 ms and the user gives up after 1 s. The rule gives 800 to
  1200 ms. Pick a value from 800 ms up to, but not including, 1000 ms, for
  example 900 ms, so the timeout fires before the user gives up.
- A request arrives with 6 s left. It waits 0.5 s in a queue, and the
  service spends 1 s on its own work before the call. It forwards a 4.5 s
  budget and skips any downstream call whose expected time is above 4.5 s.

## Retries

Required parts of a retry policy. Report each missing part as a defect.

1. Exponential backoff: the delay doubles each attempt from a base value.
2. Full jitter: pick a random wait from 0 up to the current delay.
3. A cap of 3 to 5 retries.
4. A fleet-wide retry budget: retries as a share of first-attempt calls,
   measured over a rolling window near 1 min. Once that share passes
   10-20 %, clients make no more retries and fail fast.

A retry is safe only when the operation is idempotent by its semantics, the
server removes duplicates by an idempotency key, or the first attempt never
reached the server (a refused connection or a connect timeout). A 503, a
connection reset or a read timeout can follow a write that the server
already applied.

Retry, when the retry is safe: 503 and other temporary unavailability, 429
with a retry-after delay, connect timeouts, connection resets, and read
timeouts.

Do not retry: 400 bad input, 401 and 403, 404, validation errors, and any
failure where the retry is not safe.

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
percent. Keep each database pool under the per-instance ceiling in
`capacity.md`. Decide in advance what happens past the limit: reject, or
queue with a bound.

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

A busy instance stays ready. It sheds excess work through bounded queues
and rejects past the bound with 503 or 429, so the load it cannot take is
not pushed onto the other instances. Make readiness report "not ready" only
while start-up runs, when a serving prerequisite fails its bounded check
(see `observability.md`), or when measurements show that taking the
instance out raises the serving capacity of the fleet, for example a wedged
instance that holds requests and answers none.
