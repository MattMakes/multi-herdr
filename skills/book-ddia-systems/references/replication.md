# Replication

## Topologies

- **Single leader, many followers**: all writes go to one node; followers copy its log. Simple, no write conflicts. Trade-off: the leader limits write throughput and its loss needs failover.
- **Multiple leaders**: several nodes accept writes, for example one per region. Trade-off: write availability and local latency, but concurrent writes to one record can conflict.
- **Leaderless**: clients send writes to several nodes and read from several nodes. Trade-off: no failover step, but consistency depends on quorum settings.

## Synchronous or asynchronous

- **Wait for a follower before acknowledging**: the write exists on two nodes. Trade-off: added latency, and writes stall if that follower is down.
- **Acknowledge immediately**: fast. Trade-off: if the leader dies, acknowledged writes that had not yet reached a follower are lost.
- **Middle path**: one follower synchronous, the others asynchronous. A common and usually sensible default.

## Failover hazards

When the leader is replaced, warn about:

- Split brain: more than one node thinks it holds the leader role, and each of them accepts writes.
- Lost writes: the old leader had writes that no follower received.
- Stale routing: clients still direct traffic at the former leader.

## Replica lag symptoms

| Symptom | Fix |
|---|---|
| A user saves a change, then cannot see it (read-your-writes) | For a short period after that user writes, read their data from the leader, or restrict them to followers that have already applied their latest write |
| A later read returns an older version than an earlier read did (time going backwards) | Pin each session to one follower |
| A reply shows up before the message it answers (causal order broken) | Keep causally related writes in one partition, or track causality with version vectors |

Example: a user changes their display name, reloads, and the previous name stays on screen for about 2 seconds while reads go to followers. Cause: follower lag. Fix: read-your-writes as in the first row.

## Write conflicts between writable copies

- **Last write wins by timestamp**: simple. Trade-off: the competing concurrent update is lost, and no error reports the loss.
- **Merge the values**: only works for types with a natural merge, such as sets.
- **Keep all versions**: the application or the user resolves them later. Trade-off: more application logic.
- **CRDTs** (counters, grow-only sets, observed-remove sets, last-writer registers): every copy converges with no coordination. Trade-off: only certain data shapes fit, and metadata can grow.

## Quorums in leaderless setups

With n copies, a write waits for w acknowledgements and a read queries r nodes.

- If w + r > n, every read overlaps at least one node holding the latest write.
- n = 3, w = 2, r = 2 keeps reading and writing with 1 node lost.
- n = 5, w = 3, r = 3 keeps working with 2 nodes lost.
- Sloppy quorums with hinted handoff (substitute nodes take writes during an outage of the owning nodes) improve write availability. Trade-off: the overlap guarantee no longer holds.
- Repair stale copies with read repair (a reader that sees an old version writes back the new one) or with background anti-entropy that compares replicas.

Worked check: n = 5, w = 2, r = 2. Then w + r = 4, and 4 does not exceed 5, so reads can miss the newest write. Suggest w = 3 and r = 3: the sum is 6, and the setup still tolerates 2 nodes down. Trade-off: each write and read waits for one more node.
