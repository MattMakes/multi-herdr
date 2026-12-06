# Themes

Citations: `[ND-S<n>]` is a NoSQL design source, `[NE-S<n>]` a NoSQL evolution source, `[GR-S<n>]` a graph source, and `[SYN-<id>]` a finding of the research synthesis. See `sources.md`. `p<n>` is a page of the source. `(inference)` marks a statement that no source states: treat it as a proposal, not a finding.

### TH1. Design from the access patterns, not from the entities

- **Idea.** List each query and its frequency first. Group the data that 1 request reads or writes into 1 aggregate. Key each table, partition or document by the query that reads it.
- **Benefit.** Each common request is 1 read of 1 partition. On RUBiS with 200,000 users, a workload-driven schema answered 1 transaction up to 125 times faster than an expert schema.
- **Without it.** A query that crosses aggregates needs joins in code or a full scan. A new access pattern then needs a back-fill of every item.
- Source: [ND-S2][ND-S15]; [ND-S3] p10; [ND-S18].

### TH2. Choose keys for even load and for locality, early

- **Idea.** The partition or row key decides where data lives and which reads are cheap. Spread writes across nodes, and keep data that is read together in 1 key range.
- **Benefit.** Load spreads across nodes, and range reads hit few machines. Bigtable compressed web pages 10 to 1 because related rows sat together.
- **Without it.** A key that starts with a timestamp sends all new writes to 1 node. A key cannot change in place, so the fix is a delete and a reinsert of every row.
- Source: [ND-S1] p2, p7; [ND-S27][ND-S28].

### TH3. Embed, reference or copy, by the update path

- **Idea.** Embed data that is read and changed with its parent and stays small. Reference data that grows or changes on its own. Copy a field only when its update path is known or the copy should freeze.
- **Benefit.** Reads take 1 request, and each change touches a known number of places.
- **Without it.** Unbounded arrays grow past size limits. Copies of often-changed data cause update anomalies and heavy write load.
- Source: [ND-S23][ND-S29]; [ND-S3] p10.

### TH4. Use the layout idiom of the chosen store

- **Idea.** Each variant has its own idiom: 1 table per query in Cassandra, item collections and overloaded indexes in DynamoDB, document patterns in MongoDB, few column families grouped by retention in Bigtable and HBase, `type:id` keys in Redis.
- **Benefit.** The store's strengths (sorted keys, item collections, per-family garbage collection) do the work instead of application code.
- **Without it.** Cassandra queues fill with tombstones, HBase slows above 2 or 3 families, and a single-table design with GraphQL keeps the costs without the latency benefit.
- Source: [ND-S2][ND-S19][ND-S21][ND-S26][ND-S27][ND-S28][ND-S30].

### TH5. Put an explicit version on every record

- **Idea.** Each record holds a `schema_version` field from the first release. A record without it is version 1. The code keeps 1 read handler per live version and writes only the newest.
- **Benefit.** Old and new shapes live side by side with no downtime. A batch migration that filters on the version can restart after an interruption.
- **Without it.** Handlers guess the version from which fields exist, and 2 versions with the same shape are read wrongly.
- Source: [ND-S22]; [NE-S1] p4, p7-p8; [NE-S19].

### TH6. Choose the migration timing per change: eager, lazy or hybrid

- **Idea.** Eager rewrites all records at release. Lazy rewrites each record when it is read. Hybrid strategies (incremental, predictive, adaptive) mix the 2 against limits on latency and cost.
- **Benefit.** The team pays for migration where it matters: hot data stays fast, and cold data costs nothing until it is read.
- **Without it.** Eager jobs on a busy store may find no right moment to run. Lazy migration with no sweep leaves old versions and their handlers in place for good.
- Source: [NE-S1] p2; [NE-S3] p5-p7.

### TH7. Change by expand, migrate, contract

- **Idea.** Add the new shape next to the old one. Move all readers, writers and records. Remove the old shape in a later release, after a scan shows that nothing uses it.
- **Benefit.** Each step is reversible until the contract step, and no release breaks a running reader.
- **Without it.** An in-place rename or retype breaks old readers. A removal in the same release as the code change loses data.
- Source: [NE-S20][NE-S11]; [ND-S7].

### TH8. Make serialized records and events compatible by rule

- **Idea.** In Avro, give new fields defaults. In Protocol Buffers, give new fields new tag numbers and reserve deleted ones. Check each new schema in a registry, and keep immutable event logs readable with upcasters.
- **Benefit.** Producers and consumers deploy at different times, and old data stays readable.
- **Without it.** A reused tag decodes old data into the wrong field. A non-transitive check passes a schema that cannot read old retained data.
- Source: [NE-S14][NE-S15][NE-S16][NE-S17][NE-S18][NE-S12].

### TH9. Turn enforcement on in stages, and learn the real shapes first

- **Idea.** Infer the shapes that exist in the data before a change. Add a validator once the shape is stable, starting in a permissive level. Make a field required only after every record has it.
- **Benefit.** The store rejects bad writes without blocking updates to old records.
- **Without it.** A strict validator makes updates to old invalid documents fail. A removal misses records that hold a field nobody knew about.
- Source: [ND-S24][ND-S25]; [NE-S6][NE-S7].
