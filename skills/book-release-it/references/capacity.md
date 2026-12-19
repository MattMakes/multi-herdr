# Capacity

This file helps the agent write test plans and capacity models. The agent
does not start a load test against any real system. An authorized engineer
runs the plan, with approval and safeguards.

## Test types

| Type | Shape | Purpose |
|---|---|---|
| Load | Expected peak, held 30 to 60 min | Confirm the service meets its objectives at peak |
| Stress | Add about 10 percent load every 5 min until failure | Find the breaking point and the first resource to give out |
| Endurance (soak) | Hold 70-80 % of the capacity limit for 1 to 3 days (24-72 h) | Look for leaks: set memory, handles, disk and latency of the first hour against the last hour |
| Burst (spike) | A sudden jump, 15 to 30 min | Check scale-up speed and queueing |
| Scalability | Repeat at several instance or node counts | Measure how throughput grows per added resource |

A good load script:

- Mixes realistic user journeys, with think time between steps.
- Varies its test data so caches do not hide real cost.
- Ramps up, holds at least 15 min, then ramps down.
- Sends at a fixed arrival rate (open model). The send rate must not slow
  down when replies slow down, or the test hides the problem.

## Bottleneck and capacity model

The bottleneck is whichever resource reaches its limit first. Keep a model
per service:

| Resource | Current | Limit | Action at the limit |
|---|---|---|---|
| Requests per second | | | |
| CPU | | | |
| Memory | | | |
| Database connections | | | |
| Disk IOPS | | | |
| Network throughput | | | |

## Why more resources give less than linear gain

Use the Universal Scalability Law in plain ASCII:

    C(N) = N / (1 + a*(N - 1) + b*N*(N - 1))

- N: the number of nodes or workers.
- a: the share of work that must run serially (contention).
- b: the price nodes pay to agree on shared data (coherency).

Throughput rises slower than N because of a. Past some N, the b term grows
faster than N, and throughput falls as you add nodes.

Worked example: a = 0.05, b = 0.001, N = 16.

    1 + 0.05*15 + 0.001*16*15 = 1 + 0.75 + 0.24 = 1.99
    C(16) = 16 / 1.99 = about 8.0

16 nodes give about the throughput of 8 ideal nodes.

Challenge these beliefs when they come up:

- "Autoscaling means we do not need capacity planning." Scaling has limits,
  lag and cost, and it cannot scale a shared database or a third party.
- "More app servers always help." They can overload the tier behind them
  and, past the peak of the curve, reduce throughput.

## Pool sizing

Threads:

- CPU-bound work: threads = cores.
- I/O-bound work: threads = cores x (1 + wait time / service time).

Worked example: 4 cores, and each request spends 75 percent of its time
waiting on I/O. Wait / service = 75 / 25 = 3. Threads = 4 x (1 + 3) = 16.

Connections per instance:

- Upper bound: (database connection limit - connections reserved for
  administrators and every other client) / the maximum number of instances
  that can run at once, rounded down. That maximum includes the autoscaling
  ceiling and the extra instances of a rolling deployment.
- Starting size: the p99 of measured concurrent use, raised by 20-30 %, and kept under
  the upper bound.

Worked example: the database caps connections at 200. It holds back 20 for
administrators and 30 for a batch service. 6 instances run, autoscaling may
reach 8, and a rolling deployment adds 2 more. (200 - 20 - 30) / (8 + 2) =
15 per instance at most.

Every pool also needs:

- A work queue with a fixed maximum length.
- When that queue is full, reject the work or push back on the caller. Never
  run it on the calling thread: that puts the dependency's work back on the
  request thread and defeats the pool's isolation.
- A limit on how long a checkout may wait.
- An idle limit, and retirement of each connection after 30-60 min of life.
- Periodic validation of idle connections.
- Gauges that count connections in use, connections at rest and waiting requests.
