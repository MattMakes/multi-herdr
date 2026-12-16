# Failure patterns

## Dependency audit

For each remote dependency, list which of these 6 modes it can show:

1. Refused: the connection is rejected at once.
2. Stuck connect: the TCP handshake never finishes.
3. Silent: the connection is open, and no reply ever comes.
4. Truncated: the reply stops partway through.
5. Slow: the reply comes, but far too late.
6. Malformed: the reply arrives in a shape the caller does not expect.

Rank slow replies as the most dangerous. A refusal fails fast and frees the
caller. A slow reply ties up a caller thread for its whole duration, and it
often stays under the error count that would trip a breaker, so the damage
spreads unnoticed.

Close the modes in layers, in this order:

1. Explicit timeouts (closes stuck connect, silent and slow).
2. A circuit breaker (stops calling a dependency that keeps failing).
3. A pool reserved for that dependency (keeps its failure from starving
   other work).
4. A fallback result in degraded form (cached data, a default, a reduced
   feature), only where the caller's contract accepts it. Mark the reply as
   degraded. A decision that needs authoritative data, such as a payment,
   a permission or a stock count, fails closed instead.
5. Monitoring of latency, errors and breaker state.

Also validate the reply format and size before use (closes truncated and
malformed).

## Outage triage

Match the symptoms to the patterns below. For each match, give the signal
that confirms it and the fix.

| Pattern | Signal | Fix |
|---|---|---|
| Cascade up the call chain | Callers' latency and thread use climb right after one dependency slows | Timeouts, breakers and a separate pool per dependency |
| Users multiply the load | Refresh storms, bots and scrapers, flash crowds, sessions left open, a few very heavy accounts | Rate limits per client, session caps, bot filtering, CDN caching, separate handling for heavy accounts |
| Threads blocked with no error | Thread dumps show waits on sockets, locks, DNS or log I/O, while error counts stay flat | Timeouts on every wait, a consistent lock order, finer locks, DNS caching with a timeout, asynchronous logging |
| Self-inflicted load | Spikes line up with a marketing email, a promotion, a launch hour, or cron jobs firing on the same minute fleet-wide | Warn operations before campaigns, stagger jobs with random offsets, pre-scale |
| Breaks only at scale | Fine in test, fails with more nodes or more data (for example all-to-all chatter between nodes) | Test at production scale, replace point-to-point fan-out with a shared hub |
| Fast tier swamps a slow tier | A scaled-out front end sends more calls than a back end or database can take | Match capacity between tiers, queue with back-pressure, rate limit at the boundary |
| Thundering herd | Many clients redo the same costly work after a cache entry expires or a service comes back | Request coalescing, staggered expiry with jitter, warm-up before full traffic |
| Unbounded results | A query or reply with no row or size cap grows until memory or time runs out | Limits and pagination on every query and every response |
