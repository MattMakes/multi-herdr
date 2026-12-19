# Transactions and consistency

## What each guarantee really covers

- **Atomicity**: if a crash hits partway through several writes, either all of them apply or none do. It is about crashes, not about concurrent users.
- **Consistency** (business rules hold): mostly the application's responsibility. The database only helps through constraints.
- **Durability**: committed data survives only as well as the logs, replicas and backups behind it.
- **Isolation**: comes in levels, weakest to strongest:
  1. Read uncommitted
  2. Read committed
  3. Snapshot isolation (each transaction sees one stable snapshot)
  4. Serializable (the result equals some one-at-a-time order)

Tell the user to check the actual default of their engine. Many popular engines do not run serializable unless configured to.

## Write skew

Two transactions run at once. Each reads a shared condition (for example "at least one doctor stays on call", or "this seat is free"), each decides its own change is safe, and each writes a different row. No row conflict exists, so no lock stops them, and the combined result violates the invariant.

Fixes, each with its cost:

- Serializable isolation. Trade-off: more aborts or waiting.
- Lock the rows the decision reads (`SELECT ... FOR UPDATE` style). Trade-off: contention on those rows.
- Materialize the conflict: create placeholder rows that can be locked. Trade-off: extra schema purely for locking.
- A unique constraint, for example on (event, seat). Trade-off: only works when the rule maps to uniqueness.

## Ways to reach serializable

- **Actual serial execution** on one thread. Simple. Trade-off: throughput is capped by one core, and transactions must be short.
- **Two-phase locking**: locks are held until commit. Trade-off: contention brings waiting and deadlocks.
- **Serializable snapshot isolation (optimistic)**: transactions proceed and one is aborted at commit if a conflict is detected. Trade-off: wasted work when contention is high.

## Work across nodes or services

- **Two-phase commit**: if the coordinator dies after participants vote but before it announces the outcome, participants stay blocked holding locks. Trade-off: slow and fragile, so avoid it as a default.

Prefer, in order:

1. Keep data that changes together in one partition, so a local transaction is enough.
2. A saga: a chain of local transactions, each with a compensating step that undoes it.
3. A transactional outbox: insert the event into an outbox table, inside the local transaction that also writes the data, then relay it to consumers that handle duplicates safely.

For leader election or distributed locks, use an established coordination service. Do not write a custom consensus algorithm.

## Consistency or availability during a network split

The choice only exists while the network is partitioned.

- Favouring consistency: some requests are refused during the split.
- Favouring availability: every request gets an answer, which may be stale.

When the network is healthy, a system can be both consistent and available. Many stores let each request choose its consistency level.
