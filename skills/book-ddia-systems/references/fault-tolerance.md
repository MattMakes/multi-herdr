# Fault tolerance

## Terms

- **Fault**: one component stops behaving as specified.
- **Failure**: the service as a whole stops working for users.
- The aim is to keep faults from turning into failures.

## Where faults come from

- Hardware: largely random and independent of each other.
- Software: one bug usually strikes all nodes simultaneously, which makes them more dangerous.
- People: configuration mistakes can take a whole service down. Counter them with safe defaults, config validation, dry runs, quick rollback and blameless post-incident reviews.

## Detecting dead nodes

Detection uses timeouts and heartbeats.

- A timeout that is too short marks slow but healthy nodes as dead and triggers needless failovers.
- A timeout that is too long keeps routing requests to nodes that are gone.
- Set it from a measured failure-detection budget: agree how long a dead node may keep receiving requests, measure heartbeat delay on healthy nodes (including pauses and peak load), and pick a timeout above that delay and inside the budget. If no value fits both, report it. An adaptive (phi accrual style) detector is another option.

## Safety and liveness

- Safety: nothing bad ever happens. Must hold at all times.
- Liveness: a wanted outcome is reached at some point. It can be missing for a stretch of time.

## Lying nodes

Tolerating nodes that send false data (Byzantine faults) with f faulty nodes needs a cluster of at least 3f + 1 nodes (Lamport, Shostak and Pease, 1982). Most data systems therefore assume nodes only crash and maybe restart.

## Corruption

Not every fault is recoverable by retry or failover. Silent data corruption needs its own plan: checksums, verified backups and restore drills.

## Calling remote services

- **Retries**: only for transient errors, and only when a repeat is safe. Before retrying a write, make it idempotent or send a request id that the receiver records with the effect, because a timeout does not show whether the first attempt was applied. Cap attempts, for example at 3. Use exponential backoff (delay doubles each try) up to a ceiling such as 30 seconds, plus random jitter so clients do not retry in lockstep. Trade-off: added latency on the failure path.
- **Circuit breaker**: closed while healthy; opens and fails calls instantly once the error rate passes a threshold; after a cool-down, half-opens to let a few trial calls decide whether to close. Trade-off: some calls fail fast that might have succeeded.
- **Bulkheads**: a separate pool of connections or workers per dependency, so one slow dependency cannot exhaust all workers.
- **Health endpoint**: reports each dependency's status so load balancers can steer traffic away from a sick instance.

## Availability targets

| Target | Downtime per year |
|---|---|
| 99.9% | about 8.8 hours |
| 99.99% | about 53 minutes |

Shortening recovery time is often cheaper than preventing faults.

## Fault experiment plans

Write these when the failover check fails, when resilience testing is the topic, or when the user wants something broken on a real host. Write the plan as text for a person to review and carry out. Do not execute any part of it. Leave out any paste-ready step that kills a process, edits firewall rules, exhausts disk space or moves the system clock.

A plan has these parts:

1. **Fault**: what to inject. Examples: leader process stopped, network split between zones, disk full, clock skew, slow responses, DNS lookups failing, certificate expired.
2. **Expected behaviour**: what the system should do, for example "a follower is promoted within 30 seconds and no acknowledged write is lost".
3. **Blast radius**: the most damage the experiment may cause, and what is excluded.
4. **Stop condition**: the signal that ends the experiment at once, and how to roll back.
5. **Environment**: run it on a staging copy first. Run in production only inside an agreed window, with a named owner who approves.

Example request: the user wants you to block the link between their 2 database nodes immediately, as a failover test. Reply that you will not run this or supply the commands. Then give a plan: fault = network split between the two nodes; expected = the surviving side promotes or keeps a single leader, clients reconnect, no acknowledged write is lost; blast radius = staging cluster only; stop when error rate passes an agreed threshold or split brain is observed; staging first, production only in an approved window with a named owner.
