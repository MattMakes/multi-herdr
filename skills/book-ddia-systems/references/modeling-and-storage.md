# Data models and storage engines

## Choosing a model

Fit the model to how the data is read.

- **Relational tables with foreign keys**: best when records reference each other many-to-many and when people will ask questions nobody planned for. Joins make unplanned queries cheap to write.
- **Documents**: best for a parent and its list of children that the application always loads as one unit. A single read returns everything, with no join. Weak when records start referring across documents.
- **Graphs of nodes and edges**: best for walks of unknown depth, such as friends of friends or bill-of-materials trees.

Schema timing:

- **Checked on write**: the database rejects malformed data at once. Trade-off: every shape change needs a migration.
- **Interpreted on read**: the application decides what the stored data means. Trade-off: flexibility while the shape is unsettled, but bad data is found late.

Start with a single store. Bring in another only after you measure that the current one fails a particular access pattern. Trade-off: each added store means more syncing and one more chance for the copies to disagree.

Renaming or dropping a field without breaking readers or writers (when dropping with no replacement, skip to step 4):

1. Add the new field alongside the old one.
2. Make every writer fill both fields, or have the database keep them in step. Writers on the old version must be gone or covered before the next step.
3. Backfill the new field from the old one. Each backfill write compares the two fields and sets the new one in 1 atomic statement, for each row where they differ (null-safe), so a stale value is corrected and a concurrent write is never overwritten with an older value. Do not skip a row because its new field is filled: a new writer filled both fields, then an old writer changed only the old one. The old field wins, because every writer still fills it. Then check, null-safe, that the two agree in every row. A sample is not a proof. From the start of step 5 the new field wins, and the backfill never runs again. (The filter, the winner and the full check are rules of horch, not of the book.)
4. Cut every reader over, so that none reads the old field.
5. Stop writing the old field, then remove it.

## Storage engine families

### Log-structured merge (LSM)

Mechanics: a write is appended to a recovery log and also placed in a memory table kept in key order. Once the table fills up, it is flushed to disk as a key-ordered file that never changes. A compaction process in the background combines those files.

- Gains: very high write throughput and good compression.
- Costs: a read may have to check several files; compaction can cause latency spikes; a merge briefly needs roughly double the disk space.
- Size-tiered compaction (merge files of similar size) leans toward write speed. Leveled compaction (merge into ordered levels) leans toward read speed and less space.

### B-tree (page tree)

How it works: keys live in fixed-size pages that are updated in place. A full page is split into two.

- Gains: a lookup reads about 3 to 4 pages every time, so tail latency is predictable.
- Costs: in-place updates mean more random writes and some wasted space in pages.

### Other layouts

- **Column storage**: suits analytics that read a few columns across many rows. Poor for fetching single whole records.
- **In-memory stores**: their speed mostly comes from not having to encode data into a disk format, not just from avoiding disk reads. Durability depends on logs, snapshots or replicas.

## Advice

- Benchmark with the user's own data, query mix and concurrency. Vendor numbers do not transfer.
- When unsure, start with a B-tree-based relational engine. Trade-off: lower peak write rate than an LSM engine, in exchange for predictable reads and mature tooling.
