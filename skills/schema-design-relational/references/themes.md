# Themes

Citations such as `[RD-S3] p. 7` name a source in `sources.md` and the page where it was read. A statement marked `(inference)` is a conclusion of the guidance, not a finding of a source.

## Themes

### TH1. One fact in one place

- **Idea.** Normalize to BCNF, and to 4NF where a row holds 2 independent lists. Each non-key fact then depends on the key of exactly 1 table. Denormalize only for a measured read problem, with a known update path for the copy.
- **Practical benefit.** A new attribute has 1 obvious home. A change or a deletion touches 1 row.
- **Without it.** Copies of a fact drift apart (update anomaly), and deleting the last row that holds a fact loses the fact. [RD-S3]; Fagin proves every relation has a lossless 4NF decomposition, [RD-S4] p. 1, p. 6.

### TH2. Stable identity that carries no changing meaning

- **Idea.** Give each entity a key that does not change. A surrogate key does this. Keep each business identifier as a `UNIQUE` constraint next to it. Pick the key type for the write path and the index structure.
- **Practical benefit.** Merges, splits and renamed business ids need only a remap of ids, not a change to every foreign key.
- **Without it.** A reissued or merged business id cascades through every referencing table. A random key on a clustered index fills pages to about 50% and slows inserts. [RD-S2] p. 8, [RD-S17] p. 32, [RD-S28], [RD-S30].

### TH3. Declared integrity, switched on in stages

- **Idea.** Put each invariant the application relies on into the schema: `NOT NULL`, `CHECK`, `UNIQUE`, `FOREIGN KEY`, domains. On a large table, check new rows first and old rows later.
- **Practical benefit.** Bad data is rejected at the write, from every client. A constraint also proves that a column is unused before a removal.
- **Without it.** Invariants live only in application code, and a second writer, a script or a bug breaks them silently. A constraint added with a full scan under an exclusive lock blocks writes. [RD-S19][RD-S21]; [RE-S22].

### TH4. Additive growth by expand, migrate, contract

- **Idea.** Make each change visible to running code in 3 phases. Add the new structure next to the old one. Move every reader and writer. Then remove the old structure.
- **Practical benefit.** Schema changes ship with no downtime and with a rollback path at each step.
- **Without it.** A rename, type change or drop breaks the instances of the old code that still run. [RD-S25][RD-S26][RD-S27]; [RE-S15][RE-S16]. In Wikipedia, 32% of the schema affected by evolution invalidated 77% of the lab query templates, [RE-S4] p. 7.

### TH5. Removal is a separate, proven step

- **Idea.** Stop the use of a column or table in 1 release. Prove that nothing uses it. Drop it in a later release.
- **Practical benefit.** A removal cannot break a running instance, and a missed user shows up as a loud error before data goes.
- **Without it.** Instances with a cached schema fail on the missing column, and old central tables stay forever because nobody dares to remove them. [RE-S26][RE-S16][RE-S8].

### TH6. Engine-aware online change

- **Idea.** Know which DDL your engine runs without a table copy or a long lock. Use it first. Use a shadow-table tool or a versioned-view tool for the rest.
- **Practical benefit.** Large tables change during business hours.
- **Without it.** A type change copies the table and blocks writes for the whole copy. [RE-S21][RE-S22][RE-S17].

### TH7. Time as data

- **Idea.** When the product asks "what was true at time t" or "what did we know at time t", store periods, not overwrites. Use temporal tables, a current table plus history tables, or a 6NF-style model.
- **Practical benefit.** Corrections, audits and back-dated changes are inserts. Past answers stay reproducible.
- **Without it.** An update destroys the old value. Plain keys accept overlapping periods, so 1 employee can be in 2 departments on the same day. [RD-S11] p. 142, p. 148; [RD-S12] p. 4; [RD-S5] p. 32–35.

### TH8. Flexible attributes in a bounded place

- **Idea.** Keep dense, stable data in typed columns. Put sparse, volatile or tenant-defined attributes in 1 bounded structure: a JSON column, extension tables or EAV with metadata. Promote a flexible attribute to a column when it becomes stable.
- **Practical benefit.** New attributes need no DDL, and the core schema stays typed and indexed.
- **Without it.** Either every customer request becomes a migration, or the whole schema becomes generic and loses types, constraints and speed. [RD-S13][RD-S14][RD-S18][RD-S23].

### TH9. Tenant and partition key first

- **Idea.** Choose the tenant layout and the partition key before data has to move. Put the tenant id first in each primary key. Group tables into domains that do not join across each other.
- **Practical benefit.** Tenants can be moved, restored and removed. A domain can move to its own cluster.
- **Without it.** Per-tenant restore and removal become slow, one tenant's load hurts the others, and a late shard forces a maintenance window. [RD-S24]; [RE-S23][RE-S24][RE-S25].

### TH10. Readers decoupled from storage

- **Idea.** Keep database access in 1 layer. Name columns in every query. Where old and new clients run at the same time, serve each with its own view of the same data.
- **Practical benefit.** A new column breaks no reader, and the access layer is the 1 place to find every user of a column.
- **Without it.** `SELECT *` and scattered SQL break when columns change. Each atomic schema change costs about 10 to 100 changed lines of application code, [RE-S7] p. 8; [RE-S12][RE-S14].
