# Partitioning (sharding)

## How to split keys

- **By key range**: keeps keys sorted, so range scans are cheap. Trade-off: keys that rise over time, such as timestamps, send every new write to the last partition.
- **Compound key**, for example device id then day: spreads writes across devices while a scan over time for a single device stays cheap.
- **By key hash**: load lands evenly on all partitions. Trade-off: a range scan must query every partition.
- **Consistent hashing with many virtual nodes per machine**: little data moves when machines are added or removed.

## Hot keys

Hashing cannot spread load that falls on one key; all of it lands on that key's partition.

Fixes:

- Add a small random suffix to the hot key so its writes spread across about 10 sub-keys. Readers query all sub-keys and combine the results. Trade-off: reads cost more and the application must know which keys are split.
- Shield the key with a cache, or throttle its requests.

Detection: track request rate and p99 latency per partition. A single partition that stands out is a hot spot.

Example: a live scores app hashes match ids over 12 partitions, and during a final one match takes 80 percent of writes. Hashing does not help because it is one key. Split that match id with a random suffix and merge on read, or shield it with a cache and throttling, and monitor per-partition request rates.

## Secondary indexes

- **Local index, one per partition**: a write touches only its own partition. Trade-off: a lookup by the indexed field has to ask every partition, so the response time equals that of the slowest partition.
- **Global index, partitioned by the indexed value**: a lookup asks one index partition. Trade-off: each write must also update a remote index partition, and the index can trail the data.

## Rebalancing

- Create many more partitions than machines up front and move whole partitions between machines. Simple. Trade-off: partition count is fixed early.
- Split and merge partitions by size. Adapts to data volume. Trade-off: more moving parts.
- Give each machine the same constant count of partitions. Partition size grows with data and shrinks as machines are added.

## Routing requests

Requests find the right machine through one of:

- A client library that knows the partition map.
- A routing tier in front of the cluster.
- Any node, which forwards to the owner.

The partition map is held in a coordination service or spread between nodes by gossip.
