# Decision statements

Citations such as `[RD-S3] p. 7` name a source in `sources.md` and the page where it was read. A statement marked `(inference)` is a conclusion of the guidance, not a finding of a source.

## Decision statements

Each statement lists options. Each option has 1 line for its benefit and 1 line for its cost.

### TH1. One fact in one place

**D1.** If the schema serves transactions (OLTP) and non-key fields change often, then consider normalization to BCNF and 4NF. Or consider 3NF only. Or consider a denormalized table shaped for the main screen.
- A. BCNF and 4NF.
  - Benefit: no update anomalies, and a lossless decomposition exists for every relation.
  - Cost: more tables and joins per read.
- B. 3NF only.
  - Benefit: fewer tables than 4NF when multi-valued facts are rare.
  - Cost: rows can still multiply when 1 row holds independent lists.
- C. Denormalized table.
  - Benefit: 1 read per screen.
  - Cost: every copy of a fact is an update path that code has to maintain.
- Prefer A as the default. Kent notes that full normalization is not an obligation when performance requires otherwise, so move to C only for a measured problem. Sources: [RD-S3]; [RD-S4] p. 1, p. 6.

**D2.** If 1 entity has 2 or more independent lists of facts (an employee's skills and languages), then consider 1 table per list (4NF). Or consider a JSON array per list.
- A. 1 table per list.
  - Benefit: adding a skill does not multiply rows of languages.
  - Cost: 1 more table and join per list.
- B. JSON array column.
  - Benefit: no new table, no DDL for a new list item type.
  - Cost: no foreign key into the array, and each update locks the whole row.
- Prefer A when the list items are referenced or queried on their own. Sources: [RD-S3]; [RD-S4] p. 6; [RD-S18].

**D3.** If reads outnumber writes by a large factor and a measured read path is slow because of joins, then consider an index or a narrower query first. Or consider a summary table refreshed in batches. Or consider a denormalized column kept in sync on write.
- A. Index or narrower query on the normalized schema.
  - Benefit: no second copy of any fact.
  - Cost: does not help when the join itself returns many rows.
- B. Summary table refreshed in batches.
  - Benefit: fast reads, and the source of truth stays normalized.
  - Cost: readers see stale data between refreshes.
- C. Denormalized column kept in sync on write.
  - Benefit: fresh data with 1 read.
  - Cost: each write path has to update the copy, and a missed path causes drift.
- Anchor Modeling tests found that many narrow tables can be faster than 1 wide table when queries select few attributes and the optimizer removes unused joins. So measure before you choose C. Sources: [RD-S3]; [RD-S7] p. 18–22. Option B is an (inference).

**D4.** If the main use is reporting, KPIs and aggregation over history, then consider dimensional data marts on top of a normalized or Data Vault layer. Or consider queries directly on the normalized schema.
- A. Dimensional marts on top.
  - Benefit: few joins and "very high" understandability for analysts.
  - Cost: schema changes in a dimensional model are "mostly big", so keep it as a derived layer.
- B. Queries on the normalized schema.
  - Benefit: 1 model to maintain.
  - Cost: many joins in each report.
- Giebler et al. propose dimensional marts for KPI-focused use cases on top of the Data Vault. Source: [RD-S8] p. 13–14.

**D5.** If a document records a value at a point in time (the unit price on an invoice, the address on a shipment), then consider storing the value in the document row as a historical fact. Or consider a reference to a temporal source table (D34) with the document date.
- A. Copy the value into the document row.
  - Benefit: the document stays correct when the source value changes, with no temporal join.
  - Cost: the value is stored twice, and only the copy at issue time is meaningful.
- B. Reference a temporal table by key and date.
  - Benefit: 1 place for each value and its history.
  - Cost: every read of the document needs a point-in-time join.
- (inference) from TH1 and TH7: a value fixed at issue time is a different fact from the current value, so A does not break normalization. Related sources: [RD-S3][RD-S11].

### TH2. Stable identity

**D6.** If business identifiers (customer numbers, SKUs, emails) can change, merge or be reissued, then consider a surrogate primary key with the business id as a `UNIQUE` constraint. Or consider the business id as the primary key.
- A. Surrogate key plus `UNIQUE` business id.
  - Benefit: a merge or split is a remap of ids, and foreign keys do not change when the business id changes.
  - Cost: duplicates appear unless the `UNIQUE` constraint exists, and 1 more column per table.
- B. Business id as primary key.
  - Benefit: readable keys and 1 fewer column.
  - Cost: a change of the business id cascades into every referencing table.
- Chen allows an artificial key for simplicity but usually picks a meaningful key. The refactoring catalog has moves in both directions. Prefer A when the business id has ever changed. Sources: [RD-S2] p. 8; [RD-S28].

**D7.** If 1 database creates all new ids, then consider a sequence or identity column (`bigint`). Or consider UUIDv7. Or consider UUIDv4.
- A. Sequence or identity.
  - Benefit: 8 bytes, ordered, and the best index locality.
  - Cost: needs coordination when a second writer or shard appears.
- B. UUIDv7.
  - Benefit: time-ordered like a sequence, and also safe for later distributed writers.
  - Cost: 16 bytes, and it exposes the creation time.
- C. UUIDv4.
  - Benefit: unguessable and free of coordination.
  - Cost: random inserts across the B-tree. RFC 9562 reports index-locality differences of 1 order of magnitude or more.
- Prefer A or B. Choose B when distributed writers are likely. Sources: [RD-S17] p. 4, p. 32; [RD-S30].

**D8.** If several services, shards or offline clients create ids without a central coordinator, then consider UUIDv7. Or consider UUIDv4.
- A. UUIDv7.
  - Benefit: no coordination, and B-tree inserts stay near the end of the index.
  - Cost: creation time is visible to anyone who sees the id.
- B. UUIDv4.
  - Benefit: no coordination and no information leak.
  - Cost: poor index locality on large tables.
- RFC 9562 states that auto-increment does not work well in distributed systems. A sequence is not an option here. Prefer A for primary keys. Source: [RD-S17] p. 4.

**D9.** If the engine is MySQL InnoDB, then consider a time-ordered primary key (auto-increment or UUIDv7 in `BINARY(16)`). Or consider UUIDv4.
- A. Time-ordered key.
  - Benefit: appends to the clustered index, so pages stay full.
  - Cost: UUIDv7 still uses 16 bytes in every secondary index.
- B. UUIDv4.
  - Benefit: no coordination and unguessable.
  - Cost: the primary key is the clustered index, so random keys cause page splits, pages as low as 50% full and larger secondary indexes.
- The effect is larger in MySQL than in PostgreSQL because InnoDB clusters rows by primary key. Sources: [RD-S30]; [RD-S17] p. 32.

**D10.** If ids appear in URLs, emails or APIs where guessing an id or its creation time is a risk, then consider an internal ordered key plus a separate random public id (`UNIQUE`). Or consider UUIDv4 as the only key. Or consider UUIDv7 as the only key.
- A. Internal ordered key plus public UUIDv4.
  - Benefit: index locality inside, nothing to guess outside.
  - Cost: 2 identifiers per row and 1 more unique index.
- B. UUIDv4 only.
  - Benefit: 1 identifier and no leak.
  - Cost: poor index locality (D7).
- C. UUIDv7 only.
  - Benefit: 1 identifier with good locality.
  - Cost: exposes creation order. RFC 9562 advises UUIDv4 for any security use, and no UUID as an access capability.
- Sources: [RD-S17] p. 4, p. 32.

**D11.** If the schema stores UUIDs, then consider the native or 16-byte binary type (PostgreSQL `uuid`, MySQL `BINARY(16)`). Or consider text.
- A. Binary.
  - Benefit: 128 bits instead of 288 bits as text, and faster comparisons.
  - Cost: needs conversion for display in some tools.
- B. Text.
  - Benefit: readable without conversion.
  - Cost: more than twice the space in every index that holds the key.
- RFC 9562 says UUIDs should be stored as binary where feasible. Source: [RD-S17] p. 32.

### TH3. Declared integrity, in stages

**D12.** If an invariant has to hold for every writer (several services, admin scripts, imports), then consider a declared constraint (`NOT NULL`, `CHECK`, `UNIQUE`, `FOREIGN KEY`). Or consider a check in 1 shared access layer only.
- A. Declared constraint.
  - Benefit: the database rejects bad data from every client.
  - Cost: each check runs on each write, and changes to the rule need DDL.
- B. Access-layer check only.
  - Benefit: no DDL to change the rule, and no database cost.
  - Cost: a writer that bypasses the layer breaks the rule silently.
- Qiu et al. found foreign keys rarely used in 10 open-source applications, for performance reasons. No source measures the defects this causes. Prefer A when more than 1 writer exists. Sources: [RD-S19][RD-S21]; [RE-S7] p. 6.

**D13.** If you add a `CHECK` or `FOREIGN KEY` to a large PostgreSQL table that takes live writes, then consider `ADD CONSTRAINT ... NOT VALID`, then `VALIDATE CONSTRAINT` later. Or consider a plain `ADD CONSTRAINT` in a maintenance window.
- A. `NOT VALID`, then `VALIDATE`.
  - Benefit: new rows are checked at once, and old rows are checked under the weaker `SHARE UPDATE EXCLUSIVE` lock.
  - Cost: 2 migrations, and old bad rows stay until validation finds them.
- B. Plain `ADD CONSTRAINT`.
  - Benefit: 1 step.
  - Cost: a full scan under a lock that blocks writes.
- Sources: [RD-S19]; [RE-S22].

**D14.** If a nullable column on a large PostgreSQL table becomes required, then consider `CHECK (col IS NOT NULL) NOT VALID`, `VALIDATE CONSTRAINT`, then `SET NOT NULL`. Or consider `SET NOT NULL` directly.
- A. Staged check, then `SET NOT NULL`.
  - Benefit: `SET NOT NULL` skips its full scan because a valid check proves the rule.
  - Cost: 3 steps, and a backfill has to finish first.
- B. Direct `SET NOT NULL`.
  - Benefit: 1 step.
  - Cost: a full table scan under an `ACCESS EXCLUSIVE` lock.
- Sources: [RD-S19]; [RE-S22][RE-S27].

**D15.** If the same rule applies to many columns (an email format, a non-negative amount), then consider a PostgreSQL domain. Or consider a repeated `CHECK` per column. Or consider a lookup table with a foreign key.
- A. Domain.
  - Benefit: 1 change applies to every column of that type.
  - Cost: adding a column of a domain type that has constraints rewrites the table, and domain `NOT NULL` is unreliable through outer joins.
- B. Repeated `CHECK`.
  - Benefit: each column is changed and validated on its own (D13).
  - Cost: the copies of the rule can drift apart.
- C. Lookup table.
  - Benefit: allowed values change by insert, not DDL.
  - Cost: fits value lists only, not formats or ranges.
- Put `NOT NULL` on the column, not on the domain. Sources: [RD-S21][RD-S19]. Option C is an (inference).

**D16.** If the data is sharded, or the write rate is high enough that foreign key checks are a measured cost, then consider foreign keys inside each shard or domain only, with periodic orphan scans across them. Or consider declared foreign keys everywhere.
- A. Foreign keys inside a shard or domain, scans across.
  - Benefit: works after sharding, and keeps most of the protection.
  - Cost: a cross-shard reference can break, and only a scan finds it.
- B. Declared foreign keys everywhere.
  - Benefit: no orphan rows at all.
  - Cost: impossible across shards, and each write checks the referenced row.
- Figma cannot enforce foreign keys across shards. Sources: [RE-S23]; [RE-S7] p. 6. The orphan scan is an (inference).

**D17.** If a column holds a value from a set that changes over time (status, category, country), then consider a lookup table with a foreign key. Or consider a `CHECK (col IN (...))` list. Or consider a database enum type.
- A. Lookup table.
  - Benefit: a new value is an insert, and the table can carry labels and an end date.
  - Cost: 1 more table and join.
- B. `CHECK` list.
  - Benefit: no extra table.
  - Cost: each new value is DDL, staged as in D13.
- C. Enum type.
  - Benefit: compact storage.
  - Cost: removing or renaming a value is DDL that no source here covers.
- Anchor Modeling uses "knots" for shared value sets and found them faster when few distinct values are shared by many rows. Sources: [RD-S7] p. 21; [RD-S19]. Option C is an (inference).

### TH4. Additive growth by expand, migrate, contract

**D18.** If a change only adds (a new nullable column, a new table, a new index), then consider the expand phase only: add the column nullable or with a non-volatile default. Or consider adding a `NOT NULL` column with a default in 1 step.
- A. Nullable, or with a non-volatile default.
  - Benefit: no table rewrite in PostgreSQL, and old code ignores the new column.
  - Cost: a later backfill and D14 if the column becomes required.
- B. `NOT NULL` with a default in 1 step.
  - Benefit: 1 migration.
  - Cost: during an online migration, writers that do not know the column can fail, as Shopify found.
- Shopify's migration service blocks a `NOT NULL` column without a default. Sources: [RE-S14][RE-S22][RE-S27][RE-S28]; [RD-S19].

**D19.** If a change renames or retypes a column that running code reads, then consider expand, migrate, contract with dual writes. Or consider versioned views (pgroll on PostgreSQL). Or consider an in-place change in a downtime window.
- A. Expand, migrate, contract with dual writes.
  - Benefit: every step is reversible until the old column is dropped.
  - Cost: dual-write code and a backfill for the whole transition.
- B. Versioned views.
  - Benefit: old clients keep the old name, and rollback drops the new version.
  - Cost: triggers and backfill run for the whole migration.
- C. In-place change with downtime.
  - Benefit: 1 step.
  - Cost: old readers break, and a type change rewrites the table (PostgreSQL) or copies it and blocks DML (MySQL).
- Sources: [RE-S15][RE-S16][RE-S19][RE-S21][RE-S22]; [RD-S26].

**D20.** If data moves to a new shape (a split table, a new link table, a new shard layout) and has to stay correct, then consider dual write, backfill, compare, then switch reads and writes. Or consider synchronizing triggers. Or consider logical replication.
- A. Dual write, backfill, compare, switch.
  - Benefit: proven at Stripe at full availability, and the comparison finds bugs before the switch.
  - Cost: double write cost during the migration, and the switch can still need a short window (Notion: 5 minutes).
- B. Synchronizing triggers.
  - Benefit: no application change during the transition.
  - Cost: extra work on every write, and GitHub reported outages from triggers at scale.
- C. Logical replication.
  - Benefit: no code change.
  - Cost: Notion found it could not keep up with their write volume.
- Notion had the comparison written by a different person from the migration code. Sources: [RE-S16][RE-S24][RE-S13][RE-S17].

**D21.** If a table is very large and most rows are rarely read, then consider lazy conversion on access plus a final eager sweep. Or consider an eager backfill in batches. Or consider conversion at read time only.
- A. Lazy plus final sweep.
  - Benefit: the change is fast, and it can be withdrawn with no data effect.
  - Cost: 2 code paths until the sweep finishes.
- B. Eager backfill in batches.
  - Benefit: 1 shape after the backfill, and reads stay fast.
  - Cost: load on the database for the length of the backfill.
- C. Read-time conversion only.
  - Benefit: no data change at all.
  - Cost: the database grows more complex and needs cleanup at quiet points.
- Stripe migrated lazily on update and found the remaining rows with offline jobs. Sources: [RE-S2] p. 12; [RE-S16].

**D22.** If several applications or teams read the database, then consider a long transition period with views or triggers as scaffolding and a removal date on each old structure. Or consider a short transition of 1 release.
- A. Long transition with scaffolding and removal dates.
  - Benefit: other teams move on their own schedule.
  - Cost: the scaffolding lives for quarters or years.
- B. 1-release transition.
  - Benefit: little scaffolding and a clean schema soon.
  - Cost: only safe when 1 team owns every reader.
- Ambler and Sadalage give quarters or years for shared databases. GitLab uses 1 release. Sources: [RE-S13][RE-S26].

**D23.** If clients of different versions run at the same time for a long period (mobile apps, partner integrations), then consider versioned views over 1 physical schema. Or consider compatibility in application code (dual writes, ignore rules).
- A. Versioned views (pgroll, InVerDa).
  - Benefit: each client reads and writes its own version of the same data.
  - Cost: handwritten delta code is large (359 SQL lines against 3 BiDEL lines in 1 scenario), and a read through a non-materialized version was up to 2 times slower.
- B. Application-level compatibility.
  - Benefit: no extra database objects.
  - Cost: compatibility code spreads across services.
- Sources: [RE-S10] p. 2; [RE-S19][RE-S16][RE-S26].

**D24.** If a relation is 1-to-many today but could become many-to-many, then consider a link table now. Or consider a foreign key column now, with a migration later.
- A. Link table now.
  - Benefit: a cardinality change needs no migration.
  - Cost: 1 more join, and 1-to-1 relations also get a table.
- B. Foreign key column now.
  - Benefit: simpler queries today.
  - Cost: the change later is a 4-step dual-write migration.
- Data Vault makes every link many-to-many for this reason, and Giebler et al. count the extra tables as a cost. Sources: [RD-S8] p. 14; [RD-S2]; [RE-S16].

### TH5. Removal as a separate, proven step

**D25.** If a column or table is to be removed, and deploys are rolling or an ORM caches the schema, then consider "ignore in release M, drop in release M+1, remove the ignore rule in M+2". Or consider a drop together with the code change in a maintenance window.
- A. Ignore, then drop, in separate releases.
  - Benefit: no running instance sees a missing column.
  - Cost: at least 2 releases, and the dead column stays on disk meanwhile.
- B. Drop with the code change, in a window.
  - Benefit: 1 release.
  - Cost: downtime, and instances with a cached schema fail if any still run.
- Sources: [RE-S26]; [RD-S19].

**D26.** If it is uncertain whether any code still reads or writes a column, then consider making access fail loudly (revoke access, or add a `CHECK (col IS NULL)` for writes). Or consider query logs over a full business cycle.
- A. Loud failure.
  - Benefit: a hidden user shows up at once, before data goes.
  - Cost: the hidden user fails in production.
- B. Query logs.
  - Benefit: no failure.
  - Cost: a monthly or yearly job can be missed.
- Stripe made access to a deprecated field raise a hard error. Sources: [RE-S16]; [RD-S19].

**D27.** If removed data could be needed later (audit, a mistaken removal, a returning feature), then consider rename-then-destroy-later. Or consider closing periods in a temporal or anchor model instead of deleting. Or consider an archive table before the drop.
- A. Rename, destroy later.
  - Benefit: the drop is reversible for a time.
  - Cost: storage stays used until destruction.
- B. Close periods (temporal or anchor model).
  - Benefit: history stays readable at any past time.
  - Cost: needs a temporal model from the start (TH7).
- C. Archive table, then drop.
  - Benefit: the live schema is clean at once.
  - Cost: the archive is outside the normal queries and constraints.
- Vitess renames a dropped table and destroys it later. Sources: [RE-S20]; [RD-S7][RD-S11]. Option C is an (inference).

**D28.** If the concept you need to change lives in an old, wide, central table, then consider new concepts in new tables, with the old columns deprecated slowly. Or consider a split of the wide table by D20.
- A. New tables, slow deprecation.
  - Benefit: few queries depend on the new tables, so they stay easy to change.
  - Cost: the old table keeps dead columns for a long time.
- B. Split the wide table.
  - Benefit: a clean model.
  - Cost: many queries depend on it. In Wikipedia, 32% of the schema affected broke 77% of the lab query templates.
- Vassiliadis et al. found that wide tables survive and are rarely removed, and explain it by the number of dependent queries. Sources: [RE-S8][RE-S4] p. 7; [RE-S7] p. 5.

### TH6. Engine-aware online change

**D29.** If the engine is PostgreSQL and the change adds a column, a constraint or a `NOT NULL` rule, then consider the native lock-light forms (non-volatile default, `NOT VALID`, staged `SET NOT NULL`). Or consider pgroll for changes that need both versions live.
- A. Native forms.
  - Benefit: no extra tool, and no table rewrite.
  - Cost: most other `ALTER TABLE` forms take `ACCESS EXCLUSIVE`, and rewriting forms are not MVCC-safe.
- B. pgroll.
  - Benefit: old and new schema versions are served at once, with instant rollback.
  - Cost: triggers and backfill run during the whole migration.
- Sources: [RD-S19]; [RE-S22][RE-S19].

**D30.** If the engine is MySQL 8.0 or later and the change adds, drops or renames a column, then consider `ALGORITHM=INSTANT`. Or consider gh-ost.
- A. `ALGORITHM=INSTANT`.
  - Benefit: a metadata change with no table copy.
  - Cost: only some operations qualify, and native online DDL cannot be throttled or safely interrupted.
- B. gh-ost.
  - Benefit: throttling and full pause.
  - Cost: a full table copy for a change that INSTANT does for free.
- Check the engine manual for the exact operation and version. Sources: [RE-S21][RE-S17].

**D31.** If a MySQL change needs a table copy (a type change) on a large, hot table, then consider gh-ost. Or consider pt-online-schema-change. Or consider Vitess managed migrations when Vitess runs the cluster.
- A. gh-ost (binlog).
  - Benefit: no triggers, full pause, and a test run on a replica.
  - Cost: depends on the binlog setup.
- B. pt-online-schema-change (triggers).
  - Benefit: widely used and simple.
  - Cost: extra work and lock contention on every write, no pause, and limits with foreign keys and existing triggers.
- C. Vitess managed migrations.
  - Benefit: per-shard scheduling, and a revert window of 24 hours.
  - Cost: needs Vitess.
- Sources: [RE-S17][RE-S18][RE-S20][RE-S21].

**D32.** If a migration adds a `UNIQUE` index through a shadow-table tool, then consider a duplicate check before the migration. Or consider the native index build.
- A. Duplicate check first.
  - Benefit: no rows lost.
  - Cost: 1 more query and a cleanup step.
- B. Native index build.
  - Benefit: the engine rejects duplicates with an error.
  - Cost: may lock or block on large tables, depending on the engine.
- Shopify found that a shadow-table copy silently drops duplicate rows. Source: [RE-S27].

**D33.** If the team ships several schema changes per week, then consider migrations as versioned code with automated safety rules in CI. Or consider manual review of each migration.
- A. Migrations as code with automated rules.
  - Benefit: unsafe forms (rename in place, `NOT NULL` without default, multi-table migrations) are blocked before review.
  - Cost: tooling to build, and a manual path for legitimate exceptions.
- B. Manual review.
  - Benefit: no tooling.
  - Cost: reviewers miss rules, and ad hoc DDL makes instances diverge.
- Shopify runs hundreds of migrations each week through such a service. Wikipedia had errors detectable by a tool in over 18% of its evolution steps. Sources: [RE-S14][RE-S28][RE-S5] p. 1.

### TH7. Time as data

**D34.** If the product asks "what was true at time t" for prices, contracts or entitlements (valid time), then consider an application-time period table with `PRIMARY KEY (id, period WITHOUT OVERLAPS)`. Or consider a current table plus a history table. Or consider an effective-date column with no end date.
- A. Application-time period table.
  - Benefit: the database rejects overlapping periods, and `UPDATE ... FOR PORTION OF` splits rows correctly.
  - Cost: every key, foreign key and query handles periods. PostgreSQL 19 supports it. The MySQL sources here describe no equivalent.
- B. Current table plus history table (horizontal decomposition).
  - Benefit: current-state queries stay simple and fast.
  - Cost: 2 tables per entity, and code or triggers move rows between them.
- C. Effective-date column only.
  - Benefit: 1 column.
  - Cost: plain keys do not stop overlaps, gaps or redundant rows.
- Darwen rejects a special NOW marker in periods and recommends B for current state. Sources: [RD-S12] p. 3–4; [RD-S20]; [RD-S5] p. 30–35; [RD-S11] p. 142, p. 148.

**D35.** If the product needs "what did the system record at time t" (audit, regulation), then consider a transaction-time state table maintained by the system. Or consider a tracking log of after-images written by triggers. Or consider an application-level audit table.
- A. Transaction-time state table (SQL:2011 system-versioned).
  - Benefit: sequenced queries and constraints work, and users cannot edit history.
  - Cost: more space, and engine support differs.
- B. Tracking log of after-images by triggers.
  - Benefit: the least space.
  - Cost: point-in-time and sequenced queries are harder.
- C. Application audit table.
  - Benefit: no database feature needed.
  - Cost: writes that bypass the application are not recorded.
- Snodgrass: use B when space is at a premium, and A when sequenced queries or constraints matter. Sources: [RD-S11] p. 276; [RD-S12] p. 5. Option C is an (inference).

**D36.** If the business back-dates corrections and also has to show what it knew before each correction, then consider a bitemporal table (valid time and transaction time). Or consider separate mechanisms: D34 for valid time and D35 for the audit.
- A. Bitemporal table.
  - Benefit: answers both questions in 1 query model.
  - Cost: the most complex keys and queries.
- B. Separate mechanisms.
  - Benefit: each part is simpler to build.
  - Cost: answering "what did we believe about time t1 at time t2" joins 2 structures.
- Sources: [RD-S11][RD-S12] p. 2.

**D37.** If attributes change at different times and the history of each is kept, then consider 6NF or Anchor Modeling (1 table per attribute). Or consider a wide history table with 1 row per version.
- A. 6NF or Anchor Modeling.
  - Benefit: a new attribute is a new table, and old schema versions stay valid subsets.
  - Cost: many tables, keys repeated in each, and up to 6 times larger storage when keys are long compared with values.
- B. Wide history table.
  - Benefit: few tables and simple queries for full rows.
  - Cost: a change to 1 attribute copies all others.
- In the Anchor tests, the anchor database was up to 14 times faster for queries with conditions on historized, sparse data, and up to about 29 times slower for full-row queries on dense, unhistorized data. Darwen calls 6NF possibly a bad idea for current-only data. Sources: [RD-S7] p. 19–22; [RD-S5] p. 25.

**D38.** If many source systems that change on their own are integrated into 1 store with full audit, then consider Data Vault. Or consider Anchor Modeling. Or consider a 3NF staging area.
- A. Data Vault.
  - Benefit: a new source is a new satellite, and more tools support it.
  - Cost: a "very large" number of tables, many joins, and a link table even for 1-to-1.
- B. Anchor Modeling.
  - Benefit: easier, non-destructive evolution.
  - Cost: more objects to manage, and timestamp maintenance is not automated.
- C. 3NF staging area.
  - Benefit: familiar to most teams.
  - Cost: source changes become schema changes.
- Nogueira et al. call A and B very close. Sources: [RD-S8] p. 13–14; [RD-S9] p. 3. Option C is an (inference).

**D39.** If you use PostgreSQL temporal foreign keys and need cascading actions on delete or update, then consider application code for the cascade. Or consider a plain foreign key to a non-temporal identity table, plus period checks.
- A. Application code for the cascade.
  - Benefit: keeps the temporal foreign key and its containment check.
  - Cost: the cascade logic lives outside the database.
- B. Plain foreign key to an identity table.
  - Benefit: normal cascade actions work.
  - Cost: the database no longer checks that the parent exists for the child's whole period.
- PostgreSQL temporal foreign keys do not support `CASCADE`, `SET NULL`, `SET DEFAULT` or `RESTRICT`. Source: [RD-S20]. Option B is an (inference) from the anchor pattern, [RD-S7].

**D40.** If a law or contract limits how long history is kept, or requires erasure on request, then consider disciplined removal ("vacuuming") of old history in batches. Or consider history stored per tenant or per period so it can be dropped as a unit.
- A. Batch removal of old history.
  - Benefit: works with any layout.
  - Cost: large deletes add load and leave space to reclaim.
- B. History stored as droppable units.
  - Benefit: removal is 1 cheap operation.
  - Cost: the layout has to be chosen before the data arrives.
- Snodgrass describes vacuuming a transaction-time table in a disciplined fashion. Anchor Modeling allows deletes only for erroneous data. Sources: [RD-S11] p. 276; [RD-S7] p. 15; [RD-S24]. Option B is an (inference).

### TH8. Flexible attributes in a bounded place

**D41.** If there are many possible attributes, each entity uses few of them, and new ones appear often (clinical findings, product specs), then consider EAV with a metadata layer and 1 value table per data type. Or consider a JSON column. Or consider extension tables per attribute group.
- A. EAV with metadata.
  - Benefit: a new attribute is a metadata row with no DDL.
  - Cost: attribute-centric queries ran 3 to 12 times slower, and typing and constraints are weak.
- B. JSON column.
  - Benefit: no DDL, and the values travel with the row.
  - Cost: weaker constraints, and MySQL needs a generated column to index a key.
- C. Extension tables per attribute group.
  - Benefit: typed columns and normal indexes.
  - Cost: each new group is DDL.
- Use plain columns when the data is neither sparse nor volatile. Sources: [RD-S13][RD-S18][RD-S23]; [RD-S14] p. 3.

**D42.** If each tenant defines its own fields, then consider a JSON column plus a field-definition table per tenant. Or consider extension tables. Or consider chunk tables. Or consider private tables per tenant.
- A. JSON column plus definitions.
  - Benefit: no DDL per tenant, and the definitions drive validation in code.
  - Cost: the database does not type or constrain the values.
- B. Extension tables.
  - Benefit: typed, indexed columns for common extensions.
  - Cost: the table count grows with the variety of tenants.
- C. Chunk tables.
  - Benefit: a fixed table count with typed, indexable chunks.
  - Cost: a complex query-transformation layer, and narrow chunks were up to 1 order of magnitude slower for grouping queries.
- D. Private tables per tenant.
  - Benefit: the simplest mapping.
  - Cost: throughput fell from 7,326 to 5,162 actions per minute at 50,000 tables on DB2.
- Sources: [RD-S14] p. 3–5, p. 7, p. 11; [RD-S18]. Option A is an (inference) from [RD-S18].

**D43.** If queries filter or sort on a key inside a JSON column, then consider an index on a generated column or expression. Or consider promotion of the key to a real column.
- A. Index on a generated column or expression.
  - Benefit: no data migration.
  - Cost: MySQL cannot index a JSON column directly, so each indexed key needs its own generated column.
- B. Promote to a real column.
  - Benefit: full typing, constraints and statistics.
  - Cost: a field migration (DM2).
- Promote when the key has proven stable. The generated column can be the first step. Sources: [RD-S23][RD-S18].

**D44.** If the business updates parts of a document often, or several users edit 1 document at once, then consider normalized rows. Or consider small JSON documents.
- A. Normalized rows.
  - Benefit: each update locks only its row.
  - Cost: more tables.
- B. Small JSON documents.
  - Benefit: flexible structure.
  - Cost: any update locks the whole row, so contention grows with document size.
- PostgreSQL advises that a JSON document represent an atomic datum and keep a somewhat fixed structure. Source: [RD-S18].

**D45.** If 1 entity can reference several kinds of entity (a comment on a post or a photo), then consider 1 nullable foreign key per target with a `CHECK` that exactly 1 is set. Or consider a common supertype table that every target references. Or consider 1 link table per target.
- A. 1 foreign key per target plus `CHECK`.
  - Benefit: the database enforces every reference.
  - Cost: a new target is a new column.
- B. Supertype table.
  - Benefit: 1 foreign key, and new targets join the supertype.
  - Cost: 1 more table and join.
- C. 1 link table per target.
  - Benefit: no nullable columns.
  - Cost: "all comments" reads several tables.
- Karwin lists polymorphic associations (1 column that points to different tables) as an antipattern, because the database cannot enforce the reference. That source was read as table of contents only. Sources: [RD-S29]. All 3 options are (inference).

### TH9. Tenant and partition key first

**D46.** If there are many small tenants, then consider shared tables with the tenant id first in every primary key. Or consider a schema per tenant. Or consider a database per tenant.
- A. Shared tables, tenant id first in the key.
  - Benefit: the lowest cost per tenant, and a new tenant is new rows.
  - Cost: noisy neighbors, leak risk, and slow per-tenant restore or removal.
- B. Schema per tenant.
  - Benefit: easy per-tenant customization.
  - Cost: table count grows with tenants (D49), and each change runs per schema.
- C. Database per tenant.
  - Benefit: strong isolation and per-tenant restore.
  - Cost: many databases to operate.
- Prefer A for many small tenants. Sources: [RD-S24]; [RD-S14] p. 2–3.

**D47.** If a few tenants are large, regulated, need their own restore, or need data in a specific region, then consider a database per tenant for those tenants (hybrid). Or consider shared tables for all.
- A. Hybrid: dedicated databases for some tenants.
  - Benefit: isolation where needed, and a tenant can move between shared and dedicated.
  - Cost: 2 deployment shapes to operate, and each schema change runs on every database.
- B. Shared tables for all.
  - Benefit: 1 deployment.
  - Cost: per-tenant restore and offboarding are complex and can be unacceptably slow.
- Sources: [RD-S24].

**D48.** If tenants share tables, then consider PostgreSQL row-level security with `FORCE ROW LEVEL SECURITY` and a non-owner application role. Or consider tenant filtering in 1 access layer. Or consider 1 view per tenant.
- A. Row-level security (PostgreSQL).
  - Benefit: default deny, enforced for every query of the role.
  - Cost: superusers, `BYPASSRLS` roles and unforced owners bypass it, and unique and foreign key checks ignore it.
- B. Access-layer filtering.
  - Benefit: works on MySQL and every engine.
  - Cost: 1 missed filter leaks data across tenants.
- C. View per tenant.
  - Benefit: database-level filtering on engines without row security.
  - Cost: 1 view per tenant per table.
- Sources: [RD-S22][RD-S14] p. 1–2. The MySQL options B and C are (inference); no MySQL row-security source was read.

**D49.** If the tenant count can reach tens of thousands, then consider shared tables or a database per tenant with fleet tooling. Or consider schema per tenant in 1 database.
- A. Shared tables, or database per tenant with fleet tools.
  - Benefit: no table-count limit in 1 database. Microsoft reports database per tenant at more than 100,000 databases.
  - Cost: fleet tooling for per-database operations.
- B. Schema per tenant in 1 database.
  - Benefit: simple isolation.
  - Cost: on DB2, performance degraded beyond about 50,000 tables, and index buffer hit ratio fell from 97% to 83% at 100,000 tables.
- Sources: [RD-S14] p. 2, p. 7; [RD-S24].

**D50.** If 1 database holds several product areas, or the data will outgrow 1 host, then consider domains of tables with linters against cross-domain joins and transactions. Or consider early sharding by a tenant key with many logical shards. Or consider a larger host.
- A. Domains with linters.
  - Benefit: a domain can move to its own cluster. GitHub moved 130 tables and halved load per host.
  - Cost: cross-domain queries move into application code.
- B. Early sharding with logical shards.
  - Benefit: capacity grows in small steps (Notion: 480 logical shards).
  - Cost: no cross-shard foreign keys or global unique indexes, and partial commits are possible.
- C. Larger host.
  - Benefit: no schema change.
  - Cost: delays the work, and Notion's lesson is that a late shard forces a maintenance window.
- Sources: [RE-S25][RE-S23][RE-S24].

**D51.** If sharding is likely, then consider a composite primary key that starts with the partition key (tenant id or workspace id). Or consider a global surrogate key alone.
- A. Composite key with the partition key first.
  - Benefit: every row carries its shard, so no lookup is needed.
  - Cost: wider keys and foreign keys.
- B. Global surrogate key alone.
  - Benefit: narrow keys.
  - Cost: code has to carry the partition key on the side. Notion wished it had chosen A.
- Sources: [RE-S24]; [RD-S24].

### TH10. Readers decoupled from storage

**D52.** If several codebases access the database, then consider 1 access layer or service that owns the schema. Or consider views as the published contract. Or consider direct table access by each codebase.
- A. 1 owning access layer or service.
  - Benefit: 1 place to find every user of a column, and changes stay inside 1 team.
  - Cost: other teams depend on its API.
- B. Views as the contract.
  - Benefit: tables change behind stable views.
  - Cost: views need maintenance, and writes through views are limited.
- C. Direct access.
  - Benefit: no extra layer.
  - Cost: each change waits for every codebase (D22).
- Sources: [RE-S14][RE-S12][RE-S7] p. 8; [RD-S26]. Option B is from [RE-S14].

**D53.** If application code reads with `SELECT *` or an ORM default that loads every column, then consider explicit column lists. No alternative is given, because `SELECT *` breaks or changes results when a column is added or removed, and the tactic costs only review discipline.
- A. Explicit column lists.
  - Benefit: a new column breaks no reader.
  - Cost: review discipline, and no source measures it.
- Sources: [RE-S12] (abstract only).
