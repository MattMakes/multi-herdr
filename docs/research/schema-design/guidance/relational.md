# Design guidance: relational databases

This file turns 2 research reports into questions and if-then decision statements for the design of a relational data model.
Sources: `relational-design.md` and `relational-evolution.md` in `docs/research/schema-design/`, and the synthesis `README.md`.
A citation `relational-design.md [S14] p. 7` names the report, the source id in that report's bibliography, and the PDF page where it was read.
A statement marked `(inference)` is a conclusion of this file, not a finding of a source.

## How to use this file

1. Read "When this database type fits, and when it does not". Stop if a statement sends the engineer to another type.
2. Ask the "Requirement questions" in order. The first questions change the model most.
3. For each answer, read the decision statements that the question names. Present their options with the benefit and the cost.
4. Use "Design for today" for the first version, and "Design for tomorrow" for each later change.
5. Give the engineer the "Warning signs" list, so the team knows when to come back.
6. "Open choices" lists points where the sources disagree. Present both sides. Do not pick one for the engineer.

## When this database type fits, and when it does not

Each statement uses the same form as the decision statements. Ids start with `F`.

**F1.** If queries slice the same data in many ways, ad hoc reports run next to transactions, and a write touches several entities that must stay consistent, then consider a normalized relational schema (BCNF or 4NF) with surrogate keys. Or consider a document store with a relational reporting copy.
- Relational, normalized.
  - Benefit: each fact lives in 1 table, so any new query and any change touches 1 place.
  - Cost: reads join more tables.
- Document store plus a reporting copy.
  - Benefit: reads of 1 aggregate are 1 lookup.
  - Cost: 2 stores to keep in sync, and multi-entity writes lose 1 shared transaction.
- Prefer relational when the query set is open or unknown. Source: README.md decision table, from relational-design.md [S3][S4] and nosql-design.md [S15].

**F2.** If the application reads and writes 1 cluster of data at a time (an order with its lines), and no query crosses clusters, then consider a document store. Or consider relational with a JSON column for the cluster.
- Document store.
  - Benefit: the aggregate is 1 atomic read and write.
  - Cost: atomicity holds inside the aggregate only.
- Relational row with a `jsonb` (PostgreSQL) or `JSON` (MySQL) column.
  - Benefit: keeps joins and constraints for the rest of the schema.
  - Cost: any update locks the whole row, and MySQL cannot index the column directly.
- Sources: nosql-design.md [S15][S23] (via README.md); relational-design.md [S18][S23].

**F3.** If the query set is known, stable and small, and the data volume needs low latency across many nodes, then consider a wide-column store with 1 table per query, or DynamoDB. Or consider relational with partitioning by a tenant or shard key.
- Wide-column or DynamoDB.
  - Benefit: each query is 1 partition read at any scale.
  - Cost: a new query is a new table and a new copy of the data.
- Sharded relational.
  - Benefit: keeps SQL and ad hoc queries inside 1 shard.
  - Cost: foreign keys and global unique indexes stop working across shards, and schema changes run on every shard.
- Sources: nosql-design.md [S2][S20] (via README.md); relational-evolution.md [S23][S24].

**F4.** If the main queries follow relations of variable depth (friends of friends, bill of materials, paths), then consider a labeled property graph. Or consider relational with recursive queries.
- Property graph.
  - Benefit: traversal cost follows the edges visited, not the table size.
  - Cost: weaker tooling for ad hoc aggregation and for staged schema change.
- Relational with recursive SQL.
  - Benefit: 1 store for all data.
  - Cost: each traversal step is a join. (inference)
- Source: graph.md [S21][S23] (via README.md). The relational reports have no measured comparison; the relational option is an inference.

**F5.** If facts must be answerable "as of time t", attributes change at different times, and the full history is kept for audit, then stay relational and read the theme TH7. Source: README.md decision table, from relational-design.md [S5][S7][S11].

**F6.** If the data is an immutable log of events with frequently changing event shapes, then consider an event store with versioned events. Or consider an append-only relational table with a version column. Source: nosql-evolution.md [S12][S23] (via README.md). The relational option is an (inference).

## Themes

### TH1. One fact in one place

- **Idea.** Normalize to BCNF, and to 4NF where a row holds 2 independent lists. Each non-key fact then depends on the key of exactly 1 table. Denormalize only for a measured read problem, with a known update path for the copy.
- **Practical benefit.** A new attribute has 1 obvious home. A change or a deletion touches 1 row.
- **Without it.** Copies of a fact drift apart (update anomaly), and deleting the last row that holds a fact loses the fact. relational-design.md [S3]; Fagin proves every relation has a lossless 4NF decomposition, relational-design.md [S4] p. 1, p. 6.

### TH2. Stable identity that carries no changing meaning

- **Idea.** Give each entity a key that does not change. A surrogate key does this. Keep each business identifier as a `UNIQUE` constraint next to it. Pick the key type for the write path and the index structure.
- **Practical benefit.** Merges, splits and renamed business ids need only a remap of ids, not a change to every foreign key.
- **Without it.** A reissued or merged business id cascades through every referencing table. A random key on a clustered index fills pages to about 50% and slows inserts. relational-design.md [S2] p. 8, [S17] p. 32, [S28], [S30].

### TH3. Declared integrity, switched on in stages

- **Idea.** Put each invariant the application relies on into the schema: `NOT NULL`, `CHECK`, `UNIQUE`, `FOREIGN KEY`, domains. On a large table, check new rows first and old rows later.
- **Practical benefit.** Bad data is rejected at the write, from every client. A constraint also proves that a column is unused before a removal.
- **Without it.** Invariants live only in application code, and a second writer, a script or a bug breaks them silently. A constraint added with a full scan under an exclusive lock blocks writes. relational-design.md [S19][S21]; relational-evolution.md [S22].

### TH4. Additive growth by expand, migrate, contract

- **Idea.** Make each change visible to running code in 3 phases. Add the new structure next to the old one. Move every reader and writer. Then remove the old structure.
- **Practical benefit.** Schema changes ship with no downtime and with a rollback path at each step.
- **Without it.** A rename, type change or drop breaks the instances of the old code that still run. relational-design.md [S25][S26][S27]; relational-evolution.md [S15][S16]. In Wikipedia, 32% of the schema affected by evolution invalidated 77% of the lab query templates, relational-evolution.md [S4] p. 7.

### TH5. Removal is a separate, proven step

- **Idea.** Stop the use of a column or table in 1 release. Prove that nothing uses it. Drop it in a later release.
- **Practical benefit.** A removal cannot break a running instance, and a missed user shows up as a loud error before data goes.
- **Without it.** Instances with a cached schema fail on the missing column, and old central tables stay forever because nobody dares to remove them. relational-evolution.md [S26][S16][S8].

### TH6. Engine-aware online change

- **Idea.** Know which DDL your engine runs without a table copy or a long lock. Use it first. Use a shadow-table tool or a versioned-view tool for the rest.
- **Practical benefit.** Large tables change during business hours.
- **Without it.** A type change copies the table and blocks writes for the whole copy. relational-evolution.md [S21][S22][S17].

### TH7. Time as data

- **Idea.** When the product asks "what was true at time t" or "what did we know at time t", store periods, not overwrites. Use temporal tables, a current table plus history tables, or a 6NF-style model.
- **Practical benefit.** Corrections, audits and back-dated changes are inserts. Past answers stay reproducible.
- **Without it.** An update destroys the old value. Plain keys accept overlapping periods, so 1 employee can be in 2 departments on the same day. relational-design.md [S11] p. 142, p. 148; [S12] p. 4; [S5] p. 32–35.

### TH8. Flexible attributes in a bounded place

- **Idea.** Keep dense, stable data in typed columns. Put sparse, volatile or tenant-defined attributes in 1 bounded structure: a JSON column, extension tables or EAV with metadata. Promote a flexible attribute to a column when it becomes stable.
- **Practical benefit.** New attributes need no DDL, and the core schema stays typed and indexed.
- **Without it.** Either every customer request becomes a migration, or the whole schema becomes generic and loses types, constraints and speed. relational-design.md [S13][S14][S18][S23].

### TH9. Tenant and partition key first

- **Idea.** Choose the tenant layout and the partition key before data has to move. Put the tenant id first in each primary key. Group tables into domains that do not join across each other.
- **Practical benefit.** Tenants can be moved, restored and removed. A domain can move to its own cluster.
- **Without it.** Per-tenant restore and removal become slow, one tenant's load hurts the others, and a late shard forces a maintenance window. relational-design.md [S24]; relational-evolution.md [S23][S24][S25].

### TH10. Readers decoupled from storage

- **Idea.** Keep database access in 1 layer. Name columns in every query. Where old and new clients run at the same time, serve each with its own view of the same data.
- **Practical benefit.** A new column breaks no reader, and the access layer is the 1 place to find every user of a column.
- **Without it.** `SELECT *` and scattered SQL break when columns change. Each atomic schema change costs about 10 to 100 changed lines of application code, relational-evolution.md [S7] p. 8; [S12][S14].

## Requirement questions

Ask in this order. Each question lists the answers to listen for and the statements they trigger.

### Q1. Consistency across entities

- **Ask:** "When 1 user action changes several things, for example an order, its lines and the stock count, do all of them have to succeed or fail together? Which writes can be late or approximate?"
- **Why it matters:** a multi-entity atomic write is the main reason to choose relational and to declare constraints.
- **Listen for:**
  - "All together, and reports cross many entities" → F1, D1, D12.
  - "Only inside 1 order or 1 document" → F2, D44.
  - "Few, fixed queries at very high volume" → F3.
  - "Paths and networks of unknown depth" → F4.
  - "Several services or scripts write the same tables" → D12, D16, D52.
- **Follow-up for a vague answer:** "Tell me about 1 bug where data ended up wrong. Which 2 records disagreed?"

### Q2. History and time

- **Ask:** "Does anyone need to know what a value was on a past date, or what the system showed on a past date? For which data?"
- **Why it matters:** history changes keys, constraints and every query, and it is very expensive to add after the fact.
- **Listen for:**
  - "Prices, contracts or entitlements valid from a date" → D34, D5.
  - "Audit: who changed what and when, for a regulator" → D35, D40.
  - "We back-date corrections, and also audit them" → D36.
  - "Each attribute changes on its own schedule, and we keep all history" → D37.
  - "We load from many source systems into 1 history store" → D38, D4.
  - "Only the current value matters" → D1. No temporal statement applies.
- **Follow-up for a vague answer:** "If a customer disputes an invoice from 2 years ago, what must you show them?"

### Q3. Tenants

- **Ask:** "Do you serve several customer organizations from 1 system? How many now, how many in 3 years, and how different are the largest and the smallest?"
- **Why it matters:** the tenant layout fixes the primary key shape, the security model and how a tenant is moved or deleted.
- **Listen for:**
  - "1 organization" → no tenant statement. Read D50 for domains.
  - "Hundreds to thousands of small tenants" → D46, D48.
  - "A few large or regulated tenants, or tenants that want their own restore" → D47.
  - "Tens of thousands or more" → D49.
  - "Each tenant wants its own fields" → D42.
- **Follow-up for a vague answer:** "If your largest customer leaves tomorrow, how do you delete or export all of their data?"

### Q4. Data volume and growth

- **Ask:** "How many rows does the largest table hold now, and how fast does it grow per month? Will 1 database server hold it in 3 years?"
- **Why it matters:** volume decides key type, online-change tooling, conversion strategy and when to shard.
- **Listen for:**
  - "Under a few million rows" → DT1, D18.
  - "Hundreds of millions, single hot table" → D7, D9, D21, D29, D30, D31.
  - "More than 1 host can hold" → D50, D51, F3.
- **Follow-up for a vague answer:** "How many new orders (or the main entity) do you create on a busy day?"

### Q5. Read and write ratio, and query shapes

- **Ask:** "Which 5 queries run most often? Which reports are slow or will be? About how many reads per write?"
- **Why it matters:** query shapes decide indexes, denormalization and whether a reporting model is needed.
- **Listen for:**
  - "Mostly reads, and a few join-heavy screens are slow" → D3.
  - "KPI dashboards and aggregates over history" → D4.
  - "We filter on fields inside a JSON document" → D43.
  - "Writes dominate, many small inserts" → D7, D9, D16.
- **Follow-up for a vague answer:** "Show me the screen users open most. Which data does it show?"

### Q6. Who creates identifiers

- **Ask:** "Where are new ids created: in 1 database, in several services, on devices offline, or by an outside system? Do ids appear in URLs or to customers?"
- **Why it matters:** the key is the hardest thing to change later, in every paradigm.
- **Listen for:**
  - "Business numbers can change or merge" → D6.
  - "1 database creates them" → D7.
  - "Several writers, shards or offline clients" → D8.
  - "MySQL" → D9.
  - "Ids are visible or guessable" → D10.
  - "We store UUIDs" → D11.
- **Follow-up for a vague answer:** "Has a customer number, SKU or email ever changed for an existing record?"

### Q7. Engine and platform

- **Ask:** "Which database engine and version will run this, and is it managed by a cloud service?"
- **Why it matters:** online DDL, JSON indexing, row security and temporal support differ between PostgreSQL and MySQL.
- **Listen for:**
  - "PostgreSQL" → D13, D14, D15, D29, D34, D48.
  - "MySQL" → D9, D30, D31, D43.
  - "Vitess or a sharded MySQL" → D31, D51.
- **Follow-up for a vague answer:** "Which engine does your team already operate in production?"

### Q8. Change rate and deploy style

- **Ask:** "How often do you deploy? Do old and new versions of the code run at the same time during a deploy? Do mobile or partner clients stay on old versions?"
- **Why it matters:** overlapping versions require every change to be compatible in both directions.
- **Listen for:**
  - "Rolling deploys, several times a week" → D18, D19, D25, D33.
  - "Mobile apps or partners on old versions for months" → D23, D22.
  - "We move data to new shapes soon" → D20, D21.
  - "Downtime windows are acceptable" → D19 (option C), D25 (option B).
- **Follow-up for a vague answer:** "What happens to a request that hits an old server during a deploy?"

### Q9. Flexible and custom attributes

- **Ask:** "Are there attributes that users or tenants define themselves, or attributes that most records do not have?"
- **Why it matters:** flexible attributes need a bounded place, or they spread into the whole schema.
- **Listen for:**
  - "Many attributes, each record has only a few, and new ones appear monthly" → D41.
  - "Each tenant adds its own fields" → D42.
  - "The data is a document that the business treats as 1 unit" → D44, F2.
  - "1 entity can refer to several kinds of other entity" → D45.
- **Follow-up for a vague answer:** "In the last 6 months, how many new fields did customers ask for?"

### Q10. Teams and applications that share the database

- **Ask:** "How many applications, services or teams read or write this database directly? Who owns the schema?"
- **Why it matters:** each extra reader lengthens the transition period of every change.
- **Listen for:**
  - "1 service, 1 team" → D22 (option B), D52 (option A).
  - "Several services or a BI tool read the tables" → D22, D23, D52.
  - "Large team, many migrations per week" → D33.
- **Follow-up for a vague answer:** "If you rename a column, whose code breaks?"

### Q11. Retention and regulation

- **Ask:** "How long do you keep data, and does any law or contract say when you must delete it or how long you must keep it?"
- **Why it matters:** retention and right-to-erasure rules shape history tables, tenant layout and removal steps.
- **Listen for:**
  - "Keep N years for audit" → D35, D40.
  - "Delete a person's or tenant's data on request" → D40, D47, D46.
  - "Data residency per country" → D47.
  - "Removed features may need their data back" → D27.
- **Follow-up for a vague answer:** "Has a customer or regulator asked you to delete or produce data? What did it take?"

### Q12. Relations that may change

- **Ask:** "Which relations are 1-to-1 or 1-to-many today but could become many-to-many, for example 1 owner per account becoming several?"
- **Why it matters:** a cardinality change is a data migration. A link table costs 1 join now.
- **Listen for:**
  - "Likely to change" → D24.
  - "1 row holds 2 independent lists" → D2.
  - "Status or type values that change over time" → D17.
  - "Old, wide central table already exists" → D28.
- **Follow-up for a vague answer:** "Has the business ever asked to share 1 record between 2 owners?"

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
- Prefer A as the default. Kent notes that full normalization is not an obligation when performance requires otherwise, so move to C only for a measured problem. Sources: relational-design.md [S3]; [S4] p. 1, p. 6.

**D2.** If 1 entity has 2 or more independent lists of facts (an employee's skills and languages), then consider 1 table per list (4NF). Or consider a JSON array per list.
- A. 1 table per list.
  - Benefit: adding a skill does not multiply rows of languages.
  - Cost: 1 more table and join per list.
- B. JSON array column.
  - Benefit: no new table, no DDL for a new list item type.
  - Cost: no foreign key into the array, and each update locks the whole row.
- Prefer A when the list items are referenced or queried on their own. Sources: relational-design.md [S3]; [S4] p. 6; [S18].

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
- Anchor Modeling tests found that many narrow tables can be faster than 1 wide table when queries select few attributes and the optimizer removes unused joins. So measure before you choose C. Sources: relational-design.md [S3]; [S7] p. 18–22. Option B is an (inference).

**D4.** If the main use is reporting, KPIs and aggregation over history, then consider dimensional data marts on top of a normalized or Data Vault layer. Or consider queries directly on the normalized schema.
- A. Dimensional marts on top.
  - Benefit: few joins and "very high" understandability for analysts.
  - Cost: schema changes in a dimensional model are "mostly big", so keep it as a derived layer.
- B. Queries on the normalized schema.
  - Benefit: 1 model to maintain.
  - Cost: many joins in each report.
- Giebler et al. propose dimensional marts for KPI-focused use cases on top of the Data Vault. Source: relational-design.md [S8] p. 13–14.

**D5.** If a document records a value at a point in time (the unit price on an invoice, the address on a shipment), then consider storing the value in the document row as a historical fact. Or consider a reference to a temporal source table (D34) with the document date.
- A. Copy the value into the document row.
  - Benefit: the document stays correct when the source value changes, with no temporal join.
  - Cost: the value is stored twice, and only the copy at issue time is meaningful.
- B. Reference a temporal table by key and date.
  - Benefit: 1 place for each value and its history.
  - Cost: every read of the document needs a point-in-time join.
- (inference) from TH1 and TH7: a value fixed at issue time is a different fact from the current value, so A does not break normalization. Related sources: relational-design.md [S3][S11].

### TH2. Stable identity

**D6.** If business identifiers (customer numbers, SKUs, emails) can change, merge or be reissued, then consider a surrogate primary key with the business id as a `UNIQUE` constraint. Or consider the business id as the primary key.
- A. Surrogate key plus `UNIQUE` business id.
  - Benefit: a merge or split is a remap of ids, and foreign keys do not change when the business id changes.
  - Cost: duplicates appear unless the `UNIQUE` constraint exists, and 1 more column per table.
- B. Business id as primary key.
  - Benefit: readable keys and 1 fewer column.
  - Cost: a change of the business id cascades into every referencing table.
- Chen allows an artificial key for simplicity but usually picks a meaningful key. The refactoring catalog has moves in both directions. Prefer A when the business id has ever changed. Sources: relational-design.md [S2] p. 8; [S28].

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
- Prefer A or B. Choose B when distributed writers are likely. Sources: relational-design.md [S17] p. 4, p. 32; [S30].

**D8.** If several services, shards or offline clients create ids without a central coordinator, then consider UUIDv7. Or consider UUIDv4.
- A. UUIDv7.
  - Benefit: no coordination, and B-tree inserts stay near the end of the index.
  - Cost: creation time is visible to anyone who sees the id.
- B. UUIDv4.
  - Benefit: no coordination and no information leak.
  - Cost: poor index locality on large tables.
- RFC 9562 states that auto-increment does not work well in distributed systems. A sequence is not an option here. Prefer A for primary keys. Source: relational-design.md [S17] p. 4.

**D9.** If the engine is MySQL InnoDB, then consider a time-ordered primary key (auto-increment or UUIDv7 in `BINARY(16)`). Or consider UUIDv4.
- A. Time-ordered key.
  - Benefit: appends to the clustered index, so pages stay full.
  - Cost: UUIDv7 still uses 16 bytes in every secondary index.
- B. UUIDv4.
  - Benefit: no coordination and unguessable.
  - Cost: the primary key is the clustered index, so random keys cause page splits, pages as low as 50% full and larger secondary indexes.
- The effect is larger in MySQL than in PostgreSQL because InnoDB clusters rows by primary key. Sources: relational-design.md [S30]; [S17] p. 32.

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
- Sources: relational-design.md [S17] p. 4, p. 32.

**D11.** If the schema stores UUIDs, then consider the native or 16-byte binary type (PostgreSQL `uuid`, MySQL `BINARY(16)`). Or consider text.
- A. Binary.
  - Benefit: 128 bits instead of 288 bits as text, and faster comparisons.
  - Cost: needs conversion for display in some tools.
- B. Text.
  - Benefit: readable without conversion.
  - Cost: more than twice the space in every index that holds the key.
- RFC 9562 says UUIDs should be stored as binary where feasible. Source: relational-design.md [S17] p. 32.

### TH3. Declared integrity, in stages

**D12.** If an invariant has to hold for every writer (several services, admin scripts, imports), then consider a declared constraint (`NOT NULL`, `CHECK`, `UNIQUE`, `FOREIGN KEY`). Or consider a check in 1 shared access layer only.
- A. Declared constraint.
  - Benefit: the database rejects bad data from every client.
  - Cost: each check runs on each write, and changes to the rule need DDL.
- B. Access-layer check only.
  - Benefit: no DDL to change the rule, and no database cost.
  - Cost: a writer that bypasses the layer breaks the rule silently.
- Qiu et al. found foreign keys rarely used in 10 open-source applications, for performance reasons. No source measures the defects this causes. Prefer A when more than 1 writer exists. Sources: relational-design.md [S19][S21]; relational-evolution.md [S7] p. 6.

**D13.** If you add a `CHECK` or `FOREIGN KEY` to a large PostgreSQL table that takes live writes, then consider `ADD CONSTRAINT ... NOT VALID`, then `VALIDATE CONSTRAINT` later. Or consider a plain `ADD CONSTRAINT` in a maintenance window.
- A. `NOT VALID`, then `VALIDATE`.
  - Benefit: new rows are checked at once, and old rows are checked under the weaker `SHARE UPDATE EXCLUSIVE` lock.
  - Cost: 2 migrations, and old bad rows stay until validation finds them.
- B. Plain `ADD CONSTRAINT`.
  - Benefit: 1 step.
  - Cost: a full scan under a lock that blocks writes.
- Sources: relational-design.md [S19]; relational-evolution.md [S22].

**D14.** If a nullable column on a large PostgreSQL table becomes required, then consider `CHECK (col IS NOT NULL) NOT VALID`, `VALIDATE CONSTRAINT`, then `SET NOT NULL`. Or consider `SET NOT NULL` directly.
- A. Staged check, then `SET NOT NULL`.
  - Benefit: `SET NOT NULL` skips its full scan because a valid check proves the rule.
  - Cost: 3 steps, and a backfill has to finish first.
- B. Direct `SET NOT NULL`.
  - Benefit: 1 step.
  - Cost: a full table scan under an `ACCESS EXCLUSIVE` lock.
- Sources: relational-design.md [S19]; relational-evolution.md [S22][S27].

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
- Put `NOT NULL` on the column, not on the domain. Sources: relational-design.md [S21][S19]. Option C is an (inference).

**D16.** If the data is sharded, or the write rate is high enough that foreign key checks are a measured cost, then consider foreign keys inside each shard or domain only, with periodic orphan scans across them. Or consider declared foreign keys everywhere.
- A. Foreign keys inside a shard or domain, scans across.
  - Benefit: works after sharding, and keeps most of the protection.
  - Cost: a cross-shard reference can break, and only a scan finds it.
- B. Declared foreign keys everywhere.
  - Benefit: no orphan rows at all.
  - Cost: impossible across shards, and each write checks the referenced row.
- Figma cannot enforce foreign keys across shards. Sources: relational-evolution.md [S23]; [S7] p. 6. The orphan scan is an (inference).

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
- Anchor Modeling uses "knots" for shared value sets and found them faster when few distinct values are shared by many rows. Sources: relational-design.md [S7] p. 21; [S19]. Option C is an (inference).

### TH4. Additive growth by expand, migrate, contract

**D18.** If a change only adds (a new nullable column, a new table, a new index), then consider the expand phase only: add the column nullable or with a non-volatile default. Or consider adding a `NOT NULL` column with a default in 1 step.
- A. Nullable, or with a non-volatile default.
  - Benefit: no table rewrite in PostgreSQL, and old code ignores the new column.
  - Cost: a later backfill and D14 if the column becomes required.
- B. `NOT NULL` with a default in 1 step.
  - Benefit: 1 migration.
  - Cost: during an online migration, writers that do not know the column can fail, as Shopify found.
- Shopify's migration service blocks a `NOT NULL` column without a default. Sources: relational-evolution.md [S14][S22][S27][S28]; relational-design.md [S19].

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
- Sources: relational-evolution.md [S15][S16][S19][S21][S22]; relational-design.md [S26].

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
- Notion had the comparison written by a different person from the migration code. Sources: relational-evolution.md [S16][S24][S13][S17].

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
- Stripe migrated lazily on update and found the remaining rows with offline jobs. Sources: relational-evolution.md [S2] p. 12; [S16].

**D22.** If several applications or teams read the database, then consider a long transition period with views or triggers as scaffolding and a removal date on each old structure. Or consider a short transition of 1 release.
- A. Long transition with scaffolding and removal dates.
  - Benefit: other teams move on their own schedule.
  - Cost: the scaffolding lives for quarters or years.
- B. 1-release transition.
  - Benefit: little scaffolding and a clean schema soon.
  - Cost: only safe when 1 team owns every reader.
- Ambler and Sadalage give quarters or years for shared databases. GitLab uses 1 release. Sources: relational-evolution.md [S13][S26].

**D23.** If clients of different versions run at the same time for a long period (mobile apps, partner integrations), then consider versioned views over 1 physical schema. Or consider compatibility in application code (dual writes, ignore rules).
- A. Versioned views (pgroll, InVerDa).
  - Benefit: each client reads and writes its own version of the same data.
  - Cost: handwritten delta code is large (359 SQL lines against 3 BiDEL lines in 1 scenario), and a read through a non-materialized version was up to 2 times slower.
- B. Application-level compatibility.
  - Benefit: no extra database objects.
  - Cost: compatibility code spreads across services.
- Sources: relational-evolution.md [S10] p. 2; [S19][S16][S26].

**D24.** If a relation is 1-to-many today but could become many-to-many, then consider a link table now. Or consider a foreign key column now, with a migration later.
- A. Link table now.
  - Benefit: a cardinality change needs no migration.
  - Cost: 1 more join, and 1-to-1 relations also get a table.
- B. Foreign key column now.
  - Benefit: simpler queries today.
  - Cost: the change later is a 4-step dual-write migration.
- Data Vault makes every link many-to-many for this reason, and Giebler et al. count the extra tables as a cost. Sources: relational-design.md [S8] p. 14; [S2]; relational-evolution.md [S16].

### TH5. Removal as a separate, proven step

**D25.** If a column or table is to be removed, and deploys are rolling or an ORM caches the schema, then consider "ignore in release M, drop in release M+1, remove the ignore rule in M+2". Or consider a drop together with the code change in a maintenance window.
- A. Ignore, then drop, in separate releases.
  - Benefit: no running instance sees a missing column.
  - Cost: at least 2 releases, and the dead column stays on disk meanwhile.
- B. Drop with the code change, in a window.
  - Benefit: 1 release.
  - Cost: downtime, and instances with a cached schema fail if any still run.
- Sources: relational-evolution.md [S26]; relational-design.md [S19].

**D26.** If it is uncertain whether any code still reads or writes a column, then consider making access fail loudly (revoke access, or add a `CHECK (col IS NULL)` for writes). Or consider query logs over a full business cycle.
- A. Loud failure.
  - Benefit: a hidden user shows up at once, before data goes.
  - Cost: the hidden user fails in production.
- B. Query logs.
  - Benefit: no failure.
  - Cost: a monthly or yearly job can be missed.
- Stripe made access to a deprecated field raise a hard error. Sources: relational-evolution.md [S16]; relational-design.md [S19].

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
- Vitess renames a dropped table and destroys it later. Sources: relational-evolution.md [S20]; relational-design.md [S7][S11]. Option C is an (inference).

**D28.** If the concept you need to change lives in an old, wide, central table, then consider new concepts in new tables, with the old columns deprecated slowly. Or consider a split of the wide table by D20.
- A. New tables, slow deprecation.
  - Benefit: few queries depend on the new tables, so they stay easy to change.
  - Cost: the old table keeps dead columns for a long time.
- B. Split the wide table.
  - Benefit: a clean model.
  - Cost: many queries depend on it. In Wikipedia, 32% of the schema affected broke 77% of the lab query templates.
- Vassiliadis et al. found that wide tables survive and are rarely removed, and explain it by the number of dependent queries. Sources: relational-evolution.md [S8][S4] p. 7; [S7] p. 5.

### TH6. Engine-aware online change

**D29.** If the engine is PostgreSQL and the change adds a column, a constraint or a `NOT NULL` rule, then consider the native lock-light forms (non-volatile default, `NOT VALID`, staged `SET NOT NULL`). Or consider pgroll for changes that need both versions live.
- A. Native forms.
  - Benefit: no extra tool, and no table rewrite.
  - Cost: most other `ALTER TABLE` forms take `ACCESS EXCLUSIVE`, and rewriting forms are not MVCC-safe.
- B. pgroll.
  - Benefit: old and new schema versions are served at once, with instant rollback.
  - Cost: triggers and backfill run during the whole migration.
- Sources: relational-design.md [S19]; relational-evolution.md [S22][S19].

**D30.** If the engine is MySQL 8.0 or later and the change adds, drops or renames a column, then consider `ALGORITHM=INSTANT`. Or consider gh-ost.
- A. `ALGORITHM=INSTANT`.
  - Benefit: a metadata change with no table copy.
  - Cost: only some operations qualify, and native online DDL cannot be throttled or safely interrupted.
- B. gh-ost.
  - Benefit: throttling and full pause.
  - Cost: a full table copy for a change that INSTANT does for free.
- Check the engine manual for the exact operation and version. Sources: relational-evolution.md [S21][S17].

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
- Sources: relational-evolution.md [S17][S18][S20][S21].

**D32.** If a migration adds a `UNIQUE` index through a shadow-table tool, then consider a duplicate check before the migration. Or consider the native index build.
- A. Duplicate check first.
  - Benefit: no rows lost.
  - Cost: 1 more query and a cleanup step.
- B. Native index build.
  - Benefit: the engine rejects duplicates with an error.
  - Cost: may lock or block on large tables, depending on the engine.
- Shopify found that a shadow-table copy silently drops duplicate rows. Source: relational-evolution.md [S27].

**D33.** If the team ships several schema changes per week, then consider migrations as versioned code with automated safety rules in CI. Or consider manual review of each migration.
- A. Migrations as code with automated rules.
  - Benefit: unsafe forms (rename in place, `NOT NULL` without default, multi-table migrations) are blocked before review.
  - Cost: tooling to build, and a manual path for legitimate exceptions.
- B. Manual review.
  - Benefit: no tooling.
  - Cost: reviewers miss rules, and ad hoc DDL makes instances diverge.
- Shopify runs hundreds of migrations each week through such a service. Wikipedia had errors detectable by a tool in over 18% of its evolution steps. Sources: relational-evolution.md [S14][S28][S5] p. 1.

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
- Darwen rejects a special NOW marker in periods and recommends B for current state. Sources: relational-design.md [S12] p. 3–4; [S20]; [S5] p. 30–35; [S11] p. 142, p. 148.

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
- Snodgrass: use B when space is at a premium, and A when sequenced queries or constraints matter. Sources: relational-design.md [S11] p. 276; [S12] p. 5. Option C is an (inference).

**D36.** If the business back-dates corrections and also has to show what it knew before each correction, then consider a bitemporal table (valid time and transaction time). Or consider separate mechanisms: D34 for valid time and D35 for the audit.
- A. Bitemporal table.
  - Benefit: answers both questions in 1 query model.
  - Cost: the most complex keys and queries.
- B. Separate mechanisms.
  - Benefit: each part is simpler to build.
  - Cost: answering "what did we believe about time t1 at time t2" joins 2 structures.
- Sources: relational-design.md [S11][S12] p. 2.

**D37.** If attributes change at different times and the history of each is kept, then consider 6NF or Anchor Modeling (1 table per attribute). Or consider a wide history table with 1 row per version.
- A. 6NF or Anchor Modeling.
  - Benefit: a new attribute is a new table, and old schema versions stay valid subsets.
  - Cost: many tables, keys repeated in each, and up to 6 times larger storage when keys are long compared with values.
- B. Wide history table.
  - Benefit: few tables and simple queries for full rows.
  - Cost: a change to 1 attribute copies all others.
- In the Anchor tests, the anchor database was up to 14 times faster for queries with conditions on historized, sparse data, and up to about 29 times slower for full-row queries on dense, unhistorized data. Darwen calls 6NF possibly a bad idea for current-only data. Sources: relational-design.md [S7] p. 19–22; [S5] p. 25.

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
- Nogueira et al. call A and B very close. Sources: relational-design.md [S8] p. 13–14; [S9] p. 3. Option C is an (inference).

**D39.** If you use PostgreSQL temporal foreign keys and need cascading actions on delete or update, then consider application code for the cascade. Or consider a plain foreign key to a non-temporal identity table, plus period checks.
- A. Application code for the cascade.
  - Benefit: keeps the temporal foreign key and its containment check.
  - Cost: the cascade logic lives outside the database.
- B. Plain foreign key to an identity table.
  - Benefit: normal cascade actions work.
  - Cost: the database no longer checks that the parent exists for the child's whole period.
- PostgreSQL temporal foreign keys do not support `CASCADE`, `SET NULL`, `SET DEFAULT` or `RESTRICT`. Source: relational-design.md [S20]. Option B is an (inference) from the anchor pattern, relational-design.md [S7].

**D40.** If a law or contract limits how long history is kept, or requires erasure on request, then consider disciplined removal ("vacuuming") of old history in batches. Or consider history stored per tenant or per period so it can be dropped as a unit.
- A. Batch removal of old history.
  - Benefit: works with any layout.
  - Cost: large deletes add load and leave space to reclaim.
- B. History stored as droppable units.
  - Benefit: removal is 1 cheap operation.
  - Cost: the layout has to be chosen before the data arrives.
- Snodgrass describes vacuuming a transaction-time table in a disciplined fashion. Anchor Modeling allows deletes only for erroneous data. Sources: relational-design.md [S11] p. 276; [S7] p. 15; [S24]. Option B is an (inference).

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
- Use plain columns when the data is neither sparse nor volatile. Sources: relational-design.md [S13][S18][S23]; [S14] p. 3.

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
- Sources: relational-design.md [S14] p. 3–5, p. 7, p. 11; [S18]. Option A is an (inference) from [S18].

**D43.** If queries filter or sort on a key inside a JSON column, then consider an index on a generated column or expression. Or consider promotion of the key to a real column.
- A. Index on a generated column or expression.
  - Benefit: no data migration.
  - Cost: MySQL cannot index a JSON column directly, so each indexed key needs its own generated column.
- B. Promote to a real column.
  - Benefit: full typing, constraints and statistics.
  - Cost: a field migration (DM2).
- Promote when the key has proven stable. The generated column can be the first step. Sources: relational-design.md [S23][S18].

**D44.** If the business updates parts of a document often, or several users edit 1 document at once, then consider normalized rows. Or consider small JSON documents.
- A. Normalized rows.
  - Benefit: each update locks only its row.
  - Cost: more tables.
- B. Small JSON documents.
  - Benefit: flexible structure.
  - Cost: any update locks the whole row, so contention grows with document size.
- PostgreSQL advises that a JSON document represent an atomic datum and keep a somewhat fixed structure. Source: relational-design.md [S18].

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
- Karwin lists polymorphic associations (1 column that points to different tables) as an antipattern, because the database cannot enforce the reference. That source was read as table of contents only. Sources: relational-design.md [S29]. All 3 options are (inference).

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
- Prefer A for many small tenants. Sources: relational-design.md [S24]; [S14] p. 2–3.

**D47.** If a few tenants are large, regulated, need their own restore, or need data in a specific region, then consider a database per tenant for those tenants (hybrid). Or consider shared tables for all.
- A. Hybrid: dedicated databases for some tenants.
  - Benefit: isolation where needed, and a tenant can move between shared and dedicated.
  - Cost: 2 deployment shapes to operate, and each schema change runs on every database.
- B. Shared tables for all.
  - Benefit: 1 deployment.
  - Cost: per-tenant restore and offboarding are complex and can be unacceptably slow.
- Sources: relational-design.md [S24].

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
- Sources: relational-design.md [S22][S14] p. 1–2. The MySQL options B and C are (inference); no MySQL row-security source was read.

**D49.** If the tenant count can reach tens of thousands, then consider shared tables or a database per tenant with fleet tooling. Or consider schema per tenant in 1 database.
- A. Shared tables, or database per tenant with fleet tools.
  - Benefit: no table-count limit in 1 database. Microsoft reports database per tenant at more than 100,000 databases.
  - Cost: fleet tooling for per-database operations.
- B. Schema per tenant in 1 database.
  - Benefit: simple isolation.
  - Cost: on DB2, performance degraded beyond about 50,000 tables, and index buffer hit ratio fell from 97% to 83% at 100,000 tables.
- Sources: relational-design.md [S14] p. 2, p. 7; [S24].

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
- Sources: relational-evolution.md [S25][S23][S24].

**D51.** If sharding is likely, then consider a composite primary key that starts with the partition key (tenant id or workspace id). Or consider a global surrogate key alone.
- A. Composite key with the partition key first.
  - Benefit: every row carries its shard, so no lookup is needed.
  - Cost: wider keys and foreign keys.
- B. Global surrogate key alone.
  - Benefit: narrow keys.
  - Cost: code has to carry the partition key on the side. Notion wished it had chosen A.
- Sources: relational-evolution.md [S24]; relational-design.md [S24].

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
- Sources: relational-evolution.md [S14][S12][S7] p. 8; relational-design.md [S26]. Option B is from relational-evolution.md [S14].

**D53.** If application code reads with `SELECT *` or an ORM default that loads every column, then consider explicit column lists. No alternative is given, because `SELECT *` breaks or changes results when a column is added or removed, and the tactic costs only review discipline.
- A. Explicit column lists.
  - Benefit: a new column breaks no reader.
  - Cost: review discipline, and no source measures it.
- Sources: relational-evolution.md [S12] (abstract only).

## Design for today

Statements for correctness, performance and scale at the current size. Ids start with `DT`.

**DT1.** If the largest table holds under a few million rows and 1 host serves the load, then consider the plain normalized model (D1) with declared constraints (D12) and no sharding or history tooling. Or consider partition-ready keys now (D51) at the cost of wider keys. The schemas in Qiu et al. reached 60% of their maximum size in the first 20% of the project life in 7 of 10 projects, so the first year sets most of the shape. Sources: relational-evolution.md [S7] p. 5; [S24]. The size threshold is an (inference).

**DT2.** If the model is new, then consider an entity-relationship sketch before the tables: entity sets become entity tables, and relationship sets become tables keyed by the keys of the entities they join. Or consider starting from tables directly. The sketch fixes the meaning of each entity before names spread into code. Source: relational-design.md [S2].

**DT3.** If a fact depends on only part of a composite key, or on a non-key column, then consider moving it to the table whose key it depends on (2NF, 3NF). Or consider leaving it in place with a trigger that keeps copies equal. The first removes the update anomaly. The second keeps the read shape but adds a write path. Source: relational-design.md [S3].

**DT4.** If the application relies on a rule, then consider declaring it on the first version of the table, while the table is empty. Or consider adding it later with D13. A constraint on an empty table costs nothing to add. A constraint on a large table needs staged validation and a cleanup of old rows. Sources: relational-design.md [S19]. The cost comparison is an (inference).

**DT5.** If the engine is MySQL InnoDB and the primary key is random, then consider a time-ordered key (D9) before data grows. Or consider keeping the random key and accepting larger indexes. The cost appears only as the table grows, and the key is the hardest thing to change later. Sources: relational-design.md [S30][S17] p. 32.

**DT6.** If a JSON column holds data the team already queries by key, then consider typed columns for those keys now (D43). Or consider generated columns for them. PostgreSQL recommends a somewhat fixed structure even for flexible documents. Sources: relational-design.md [S18][S23].

**DT7.** If tenants share tables, then consider putting the tenant id first in every primary key and every index from the first migration. Or consider adding it later. Adding it later rewrites every key and foreign key. Sources: relational-design.md [S24]; relational-evolution.md [S24].

**DT8.** If a history requirement exists at all (Q2), then consider the temporal structure in the first version (D34, D35). Or consider adding history later. Past values that were overwritten before the history table existed cannot be recovered. Source: relational-design.md [S11]. The point about lost past values is an (inference).

## Design for tomorrow

Statements for adding, changing and removing fields, entities and relations. Each says how to keep the step reversible. Ids start with `DM`. Each step runs only after the step before it is deployed everywhere.

**DM1. Add a field.** If you add a field, then consider: add the column nullable or with a non-volatile default, deploy writers, backfill in batches or lazily, stage `NOT NULL` (D14), then deploy readers. Or consider adding it inside a JSON column first and promoting it later (D43). Reversible: until readers depend on it, dropping the new column undoes the change. Sources: relational-evolution.md [S22][S16][S27]; relational-design.md [S19].

**DM2. Rename or retype a field.** If you rename or retype a field, then consider expand, migrate, contract (D19 option A): new column, dual write, backfill, compare reads, switch reads, switch writes, then DM3 for the old column. Or consider pgroll views so old clients keep the old name (D19 option B). Reversible: until the contract step, reads can switch back to the old column. Sources: relational-evolution.md [S15][S13][S16][S19].

**DM3. Remove a field.** If you remove a field, then consider: remove code references and ignore it in the ORM (release M), make leftover access fail loudly, wait the transition period, drop it (release M+1), and remove the ignore rule (release M+2). Or consider a rename first and a drop later. Reversible: until the drop, re-adding the reference restores the field. After the drop, only a backup or a rename-then-destroy window (D27) restores it. Sources: relational-evolution.md [S26][S16][S13][S20].

**DM4. Add an entity.** If you add an entity, then consider a new table in a named domain, with a surrogate key, a `UNIQUE` natural key and its tenant or shard key (D6, D46, D50). Or consider a new attribute group on an existing table (D28 warns against this for old, wide tables). Reversible: a new table with no readers drops cleanly. Sources: relational-design.md [S2][S17]; relational-evolution.md [S23][S25].

**DM5. Split or merge entities.** If you split or merge entities, then consider: create the target tables, dual write, backfill, verify by sampled comparison and dark reads, switch reads, switch writes, keep a view under the old name for slow readers, then drop the old table and view. Or consider an SMO-based plan (`DECOMPOSE TABLE`, `MERGE TABLE`) as the review vocabulary to show which step loses information. Reversible: until the old table drops, reads can switch back. A merge with a `UNIQUE` index added through a shadow tool can lose rows silently (D32), so check duplicates first. Sources: relational-evolution.md [S16][S24][S4][S27]; relational-design.md [S15][S26][S28].

**DM6. Remove an entity.** If you remove an entity, then consider: remove code (release M), drop each foreign key that points at it in its own migration (release M+1), drop the table in a later migration, and record it in a deleted-tables list. Or consider closing its periods in a temporal or anchor model instead (D27 option B). Reversible: rename-then-destroy (Vitess) or an archive table keeps a recovery window. Sources: relational-evolution.md [S26][S20]; relational-design.md [S7][S11].

**DM7. Add a relation.** If you add a relation, then consider a nullable foreign key column, a backfill, then the constraint `NOT VALID` and `VALIDATE` (D13). Or consider a link table when the cardinality may change (D24). In a sharded schema, keep the relation inside 1 domain or colo. Reversible: dropping the constraint and the column undoes it. Sources: relational-evolution.md [S22][S23]; relational-design.md [S8].

**DM8. Change a relation's cardinality.** If a 1-to-many relation becomes many-to-many, then consider: create the link table, dual write the old foreign key and the link rows, backfill and verify, move reads then writes to the link table, then remove the old column with DM3. Or consider a link table from the start (D24), so this step is not needed. Reversible: until DM3, reads can return to the old column. Sources: relational-evolution.md [S16]; relational-design.md [S2][S8].

**DM9. Remove a relation.** If you remove a relation, then consider: remove code that follows it, drop the foreign key constraint in its own migration, then drop the column or link table with DM3. Or consider keeping the constraint and only stopping writes, if old rows still need it for history. Reversible: until the column drops, re-adding the constraint with `NOT VALID` restores it. Source: relational-evolution.md [S26]. The second option is an (inference).

**DM10. Promote or demote flexible attributes.** If a JSON or EAV attribute becomes stable and widely queried, then consider promoting it to a column through a generated column first (DM1, D43). If a column becomes sparse and rarely used, then consider moving it into the flexible structure with DM2 and DM3. Reversible: the generated column keeps the JSON key as the source until the promotion completes. Sources: relational-design.md [S23][S13]. Demotion is an (inference).

## Warning signs

Each sign names the statements to read again.

| Id | Sign in the running system | Read again |
|---|---|---|
| W1 | The same fact differs between 2 tables, or a fix updates the same value in several places. | D1, D3, DT3 |
| W2 | Insert latency grows with table size, index pages are far from full, or secondary indexes are much larger than the data, on a random primary key. | D7, D8, D9, DT5 |
| W3 | A business id change or a customer merge needs a script that updates many tables. | D6 |
| W4 | Orphan rows or invalid values appear, and the write came from a script or another service. | D12, D16 |
| W5 | A migration holds a lock that blocks writes, or replica lag grows during a migration. | D13, D14, D29, D30, D31 |
| W6 | Running instances fail with "column does not exist" during a deploy. | D25, DM3 |
| W7 | Dual-write or sync-trigger code is still present months after a migration. | D19, D20, D22 |
| W8 | A dispute or an audit cannot be answered because the old value was overwritten. | D34, D35, D36, DT8 |
| W9 | History tables grow faster than live tables, or a retention deadline passes without deletion. | D37, D40 |
| W10 | Most queries filter on keys inside a JSON column, or the same JSON keys exist in nearly every row. | D43, D44, DM10 |
| W11 | Attribute queries over EAV tables are slow, or bad values pass because EAV values are untyped. | D41, DM10 |
| W12 | 1 tenant's load slows other tenants, or a tenant restore takes hours. | D46, D47 |
| W13 | The table count in 1 database reaches tens of thousands, or the index buffer hit ratio falls. | D49, D42 |
| W14 | A query returns rows of another tenant, or a role with owner or `BYPASSRLS` rights serves requests. | D48 |
| W15 | Cross-domain joins block a move of tables to another cluster, or the host is near its limit. | D50, D51 |
| W16 | A schema change needs edits in many codebases, or `SELECT *` breaks after a new column. | D52, D53, D22 |
| W17 | A 1-to-1 or 1-to-many relation needs a second owner. | D24, DM8 |
| W18 | Overlapping or gapped periods exist for 1 key in a history table. | D34, D36 |

## Worked example

A small business-to-business invoicing service. It runs on PostgreSQL 19.

### Interview answers

1. **Q1 Consistency.** "An invoice and its lines are saved together. Monthly reports join customers, invoices and products."
2. **Q2 History.** "Product prices change, and an invoice shows the price at its issue date. Tax law requires us to show every invoice change for 7 years."
3. **Q3 Tenants.** "About 300 small companies now, maybe 3,000 in 3 years. 2 banks want their data in their own database."
4. **Q6 Identifiers.** "Only our 1 service creates ids. Invoice ids appear in links that customers email around."
5. **Q8 Deploys.** "Rolling deploys several times a week. 4 engineers, 1 service."
6. **Q9 Flexible attributes.** "Each company wants 2 to 5 custom fields on its customers."

### Statements triggered

| Answer | Statements | Choice made |
|---|---|---|
| 1 | F1, D1, D12 | Relational, BCNF, declared foreign keys and checks. |
| 2 | D34, D5, D35, D40 | `product_prices` as an application-time period table. Invoice lines copy the unit price (D5 option A). An audit table of after-images by trigger (D35 option B), removed in batches after 7 years (D40 option A). |
| 3 | D46, D47, D48, DT7, D51 | Shared tables with `tenant_id` first in each key, row-level security with a non-owner role. The 2 banks get dedicated databases with the same schema (hybrid). |
| 4 | D7, D10, D11 | Internal `bigint` identity keys. A public `uuid` (v4) column on invoices for links. |
| 5 | D18, D19, D25, D33 | Additive migrations, expand-migrate-contract for renames, ignore-then-drop for removals, migration rules in CI. D22 option B: 1-release transitions, because 1 team owns every reader. |
| 6 | D42, D43 | A `jsonb` column `custom_fields` on customers, validated against a `custom_field_definitions` table. Promote a field to a column if many tenants query it. |

### Resulting model

```sql
CREATE TABLE tenants (
  tenant_id   bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  name        text NOT NULL,
  placement   text NOT NULL CHECK (placement IN ('shared', 'dedicated'))
);

CREATE TABLE customers (
  tenant_id     bigint NOT NULL REFERENCES tenants,
  customer_id   bigint GENERATED ALWAYS AS IDENTITY,
  customer_no   text   NOT NULL,
  name          text   NOT NULL,
  custom_fields jsonb  NOT NULL DEFAULT '{}',
  PRIMARY KEY (tenant_id, customer_id),
  UNIQUE (tenant_id, customer_no)
);

CREATE TABLE custom_field_definitions (
  tenant_id  bigint NOT NULL REFERENCES tenants,
  field_key  text   NOT NULL,
  data_type  text   NOT NULL CHECK (data_type IN ('text', 'number', 'date')),
  PRIMARY KEY (tenant_id, field_key)
);

CREATE TABLE products (
  tenant_id   bigint NOT NULL REFERENCES tenants,
  product_id  bigint GENERATED ALWAYS AS IDENTITY,
  sku         text   NOT NULL,
  PRIMARY KEY (tenant_id, product_id),
  UNIQUE (tenant_id, sku)
);

CREATE TABLE product_prices (
  tenant_id   bigint    NOT NULL,
  product_id  bigint    NOT NULL,
  valid       daterange NOT NULL,
  unit_price  numeric(12,2) NOT NULL CHECK (unit_price >= 0),
  PRIMARY KEY (tenant_id, product_id, valid WITHOUT OVERLAPS),
  FOREIGN KEY (tenant_id, product_id) REFERENCES products
);

CREATE TABLE invoices (
  tenant_id    bigint NOT NULL,
  invoice_id   bigint GENERATED ALWAYS AS IDENTITY,
  public_id    uuid   NOT NULL UNIQUE,
  customer_id  bigint NOT NULL,
  issued_on    date   NOT NULL,
  PRIMARY KEY (tenant_id, invoice_id),
  FOREIGN KEY (tenant_id, customer_id) REFERENCES customers
);

CREATE TABLE invoice_lines (
  tenant_id   bigint NOT NULL,
  invoice_id  bigint NOT NULL,
  line_no     int    NOT NULL,
  product_id  bigint NOT NULL,
  quantity    numeric(12,3) NOT NULL CHECK (quantity > 0),
  unit_price  numeric(12,2) NOT NULL,
  PRIMARY KEY (tenant_id, invoice_id, line_no),
  FOREIGN KEY (tenant_id, invoice_id) REFERENCES invoices,
  FOREIGN KEY (tenant_id, product_id) REFERENCES products
);

CREATE TABLE invoice_audit (
  tenant_id   bigint      NOT NULL,
  invoice_id  bigint      NOT NULL,
  changed_at  timestamptz NOT NULL,
  after_image jsonb       NOT NULL,
  PRIMARY KEY (tenant_id, invoice_id, changed_at)
);
```

`WITHOUT OVERLAPS` on a key that also has plain `bigint` columns needs the `btree_gist` extension in PostgreSQL. (inference from the PostgreSQL index rules; relational-design.md [S20] documents the key form.)
Row-level security is enabled and forced on every table with a `tenant_id`, and the service connects as a role that is not the table owner (D48).
The custom-field values are checked in the access layer against `custom_field_definitions`, because the database does not type `jsonb` keys (D42 option A).
The model is an (inference) built from the statements above. No source describes this application.

## Open choices

Points where the sources disagree. Each side names the condition that favors it.

| Id | Question | Side A, and when it fits | Side B, and when it fits |
|---|---|---|---|
| OC1 | How far to normalize | Denormalize for performance when a read path is measured slow; full normalization is not an obligation (Kent). Dimensional models need fewer joins and are easier to understand. Fits reporting and KPI use. relational-design.md [S3][S8] p. 14 | High normalization is often faster through table elimination when queries touch few attributes, data is sparse or historized, and keys are short. Fits history-keeping models. relational-design.md [S7] p. 19–22 |
| OC2 | Where 6NF belongs | Possibly a bad idea for current-only data. Fits OLTP without history. relational-design.md [S5] p. 25 | Applied to all data for non-destructive evolution. Fits warehouses with constant source change. relational-design.md [S7] p. 1, p. 29 |
| OC3 | Natural or surrogate key | A meaningful key when one exists (Chen). Fits business ids that do not change. relational-design.md [S2] p. 8 | An artificial key for simplicity. Fits ids that can change or merge. relational-design.md [S2] p. 8; [S28]. No measured evidence on either side. |
| OC4 | UUIDv7 or UUIDv4 | UUIDv7 for index locality. Fits primary keys on large tables. relational-design.md [S17] p. 32; [S30] | UUIDv4 for any security use. Fits ids exposed to users. relational-design.md [S17] |
| OC5 | EAV and generic structures | Right for sparse, numerous, volatile attributes with a metadata layer. relational-design.md [S13] | An antipattern for ordinary data; JSON documents with a somewhat fixed structure. relational-design.md [S29][S18] |
| OC6 | Anchor Modeling or Data Vault | Anchor: easier, non-destructive evolution. Fits fast-changing models with a small team that accepts many tables. relational-design.md [S9] p. 3; [S7] | Data Vault: fewer objects, more tool support, proven across domains. Fits integration of many sources with existing tooling. relational-design.md [S9] p. 3; [S8] |
| OC7 | Per-tenant tables or databases | Many per-tenant tables in 1 database degrade beyond about 50,000 tables. relational-design.md [S14] p. 2, p. 7 | Database per tenant is practical at more than 100,000 databases with fleet tools. relational-design.md [S24]. The 2 measure different things: tables in 1 database, against databases in a managed service. |
| OC8 | Declared foreign keys | Staged, low-lock foreign keys are available. Fits a single database with several writers. relational-design.md [S19][S20] | Rarely used in practice for performance, and impossible across shards. Fits sharded or very high write rates. relational-evolution.md [S7] p. 6; [S23] |
| OC9 | Compatibility in the database or the application | Views and triggers keep old versions alive (pgroll, InVerDa). Fits many client versions at once. relational-evolution.md [S10][S19][S14] | Dual writes and ORM ignore rules. Fits 1 team that owns every reader. relational-evolution.md [S16][S24][S26] |
| OC10 | Triggers or log-based change capture | Triggers (pt-osc, LHM, pgroll, refactoring scaffolding). Fits moderate write rates. relational-evolution.md [S13][S18][S19] | Binlog-based (gh-ost), after triggers caused outages at GitHub. Fits hot tables at large scale. relational-evolution.md [S17] |
| OC11 | Length of a transition period | Quarters or years for shared databases. relational-evolution.md [S13] | 1 release at GitLab, with 1 team that owns all code. relational-evolution.md [S26] |
| OC12 | Native online DDL or external tools | MySQL 8.0 runs many changes instantly. Fits operations listed as INSTANT. relational-evolution.md [S21] | gh-ost, because native DDL could not be throttled or interrupted. Fits long copies on hot tables. relational-evolution.md [S17] |
| OC13 | Eager or lazy conversion | Eager: later reads stay fast, and the old shape is gone by a date. relational-evolution.md [S2] p. 12 | Lazy: the change is fast and can be withdrawn, but needs a final sweep. Stripe used both. relational-evolution.md [S2] p. 12; [S16] |
| OC14 | How much schemas change | About 65 atomic changes per release. Design every table for change. relational-evolution.md [S7] p. 5 | Most tables are rigid or quiet. Design for change in the 20–30% of tables that take 80% of changes. relational-evolution.md [S8]; [S7] p. 1 |
