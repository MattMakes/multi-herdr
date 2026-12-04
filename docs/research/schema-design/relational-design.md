# Relational schema design for growth and contraction

Research report. Scope: the design of relational schemas that must grow (add entities, attributes, relations, access patterns, tenants) and contract (deprecate, remove, merge or split them without downtime or data loss).

## Summary

1. Normalize to BCNF/4NF by default. Each fact then lives in one place, so a change touches one table [S1][S3][S4].
2. Change the schema by expand, migrate, contract. Old and new shapes coexist until every reader moves [S25][S26][S27].
3. Use constraints, domains and staged validation (`NOT VALID`, then `VALIDATE`) to make each step safe and cheap [S19][S21].
4. Use a stable surrogate key that carries no business meaning. Prefer time-ordered keys (sequence or UUIDv7) for B-tree inserts [S2][S17][S30].
5. Where history or heavy change is the main requirement, split into 6NF-style tables (Anchor Modeling, Data Vault) or temporal tables. Each change is then an addition, not an alteration [S5][S7][S8][S12].

Generic structures (EAV, JSON) and per-tenant schemas help only in narrow cases. Each has clear costs [S13][S14][S18][S24].

## Techniques

Each entry has 5 parts: what it is, when to use it, growth, contraction, costs.

### T1. Normalization to BCNF and 4NF

- **What it is.** Codd defined the relational model so that programs do not depend on storage order, indexes or access paths. He named the goal "data independence", "the independence of application programs and terminal activities from growth in data types and changes in data representation" [S1]. Normal forms remove redundancy inside one table. 2NF and 3NF remove facts that depend on part of the key or on a non-key field. 4NF removes independent multi-valued facts in one row. 5NF removes rows that can be rebuilt from smaller rows [S3]. Fagin defined 4NF and proved that 4NF is strictly stronger than BCNF ("Codd's improved third normal form"). He also proved that every relation can be decomposed into 4NF without loss of information [S4].
- **When to use it.** Default for operational (OLTP) schemas whose non-key fields change often [S3].
- **Growth.** A new attribute goes into the one table whose key it depends on. A new independent multi-valued fact gets its own table, so existing rows do not multiply [S3].
- **Contraction.** A fact stored once is removed once. Merge and split become table-level operations that preserve information, because the decomposition is lossless [S4].
- **Costs.** Reads join more tables. Kent states "there is no obligation to fully normalize all records when actual performance requirements are taken into account" [S3]. Normal forms only address redundancy inside one table, not across tables [S3].

### T2. Conceptual modeling with the entity-relationship model

- **What it is.** Chen's ER model describes entity sets, relationship sets and attributes. It maps to "entity relations" (one row per entity, keyed by the entity's primary key) and "relationship relations" (keyed by the primary keys of the entities involved) [S2].
- **When to use it.** Before tables exist, and again before each large change, to agree on the meaning of each entity and relationship [S2].
- **Growth.** A new relationship becomes a new relationship relation. Existing entity relations do not change [S2].
- **Contraction.** A relationship that is no longer needed is one relationship relation to drop. Entity tables stay intact [S2].
- **Costs.** The ER model is conceptual only. It does not say how to migrate data or keep old readers working [S8].

### T3. Key strategy: surrogate keys, natural keys, sequences and UUIDs

- **What it is.** Chen allows an "artificial attribute" as a key "if simplicity in identifying entities is desired", but says "we usually choose a semantically meaningful key" when one exists [S2]. A surrogate key is an internal identifier with no business meaning. Wieringa and de Jonge compare object identifiers, surrogates and keys, with attention to how identifiers are recognized and authenticated [S31].
- **When to use it.**
  - Use a surrogate primary key for entities whose business identifiers can change, merge or be reissued. Keep the natural key as a `UNIQUE` constraint.
  - Use a database sequence when one database issues all ids.
  - Use a UUID when many writers create ids without coordination. RFC 9562 states that auto-increment "does not work well" in distributed systems because coordination becomes "a burden" [S17].
  - Prefer UUIDv7 over UUIDv4 for primary keys. RFC 9562 states that random UUIDs "have poor database-index locality" and that the effect on B-trees "can be dramatic" [S17]. In MySQL InnoDB the primary key is the clustered index, so random keys cause page splits, pages as low as 50% full, and larger secondary indexes [S30].
- **Growth.** A surrogate key never changes, so new foreign keys from new tables stay valid when business identifiers change. UUIDs let new services and new shards create rows without a central sequence [S17].
- **Contraction.** Merging two entities, or splitting one, needs only a remap of surrogate ids. No business data in the key has to change. The refactoring catalog of Ambler and Sadalage lists both "Introduce Surrogate Key" and "Replace Surrogate Key With Natural Key" [S28].
- **Costs.** A surrogate key does not stop duplicate business entities unless a unique constraint also exists. UUIDs use 16 bytes against 4 or 8 for an integer [S30]. UUIDv7 exposes creation order. RFC 9562 says to use UUIDv4 "if UUIDs are required for use with any security operation" and that UUIDs must not be used as capabilities [S17].

### T4. Expand, migrate, contract (parallel change)

- **What it is.** Each change has 3 phases. Expand: "augment the interface to support both the old and the new versions". Migrate: move every client to the new version. Contract: "remove the old version" [S27]. Sato states "most database refactorings follow the parallel change pattern" [S27]. Sadalage and Fowler call the middle phase a transition period, "a period of time when the database supports both the old access pattern and the new ones simultaneously" [S26]. Stripe ran this as 4 steps: dual write and backfill, switch reads, switch writes, remove old data. Stripe ran it with all services "operating at 100%" [S25].
- **When to use it.** Every change that a running reader or writer can observe: rename, type change, split, merge, drop.
- **Growth.** New tables or columns arrive first and are filled by dual writes and backfill. Old code keeps working [S25].
- **Contraction.** Removal is the last step, after every reader has moved. It is safe because nothing depends on the old shape any more [S25][S27].
- **Costs.** Dual writes and backfills add load and code for the length of the transition. The transition structures (for example a view with the old table name) add complexity and must be removed afterwards [S26].

### T5. Small, versioned migrations and schema modification operators

- **What it is.** Each schema change is a small, numbered, version-controlled script. "Our usual rule is to make each database change as small as possible" [S26]. A database refactoring has 3 parts: schema change, data migration and access-code change [S26]. Ambler and Sadalage catalog refactorings such as Rename Column, Drop Column, Split Table and Merge Tables [S28]. PRISM formalizes changes as Schema Modification Operators (SMOs), each "an atomic action" on schema and data, and uses them to rewrite old queries for the new schema [S15].
- **When to use it.** Always. The evidence says schemas change often: Wikipedia had 170+ schema versions in 4.5 years [S15]. In 10 open-source applications, schemas "evolve frequently" and schema changes "induce significant code-level modifications" [S16].
- **Growth.** Add Table and Add Column are the most common change types, and they are additive [S16].
- **Contraction.** SMOs such as drop column, merge table and decompose table describe contraction precisely. PRISM can tell which SMOs are invertible and which lose information [S15].
- **Costs.** Change is uneven: "80% of the schema changes happened in 20-30% of the tables, while nearly 40% of the tables did not change" [S16]. Tooling for automatic query rewriting is research-grade [S15].

### T6. Constraints, check constraints and domain types

- **What it is.** Declared rules the database enforces: `PRIMARY KEY`, `UNIQUE`, `FOREIGN KEY`, `CHECK`, `NOT NULL`, and domains. A domain is a type with constraints. PostgreSQL: "Domains are useful for abstracting common constraints on fields into a single location for maintenance" [S21].
- **When to use it.** On every invariant the application relies on. Add them in stages on large tables.
- **Growth.** A new rule is added without a long lock. PostgreSQL `ADD CONSTRAINT ... NOT VALID` "does not scan the table and can be committed immediately". New rows are checked at once. `VALIDATE CONSTRAINT` later scans old rows under a weaker `SHARE UPDATE EXCLUSIVE` lock [S19]. A valid `CHECK (col IS NOT NULL)` lets `SET NOT NULL` skip its full scan [S19]. `ADD COLUMN` with a non-volatile default needs no table rewrite [S19].
- **Contraction.** Constraints prove that a column or row is unused before you drop it, and they block new writes to deprecated values. `DROP COLUMN` is quick but "will not immediately reduce the on-disk size" [S19]. One domain change applies to every column of that type [S21].
- **Costs.**
  - `ALTER COLUMN ... TYPE` "will normally cause the entire table and its indexes to be rewritten", and can need double the disk space [S19].
  - Adding a column of a domain type that has constraints causes a full rewrite [S19].
  - Domain `NOT NULL` is not reliable: outer joins can still produce NULL. PostgreSQL advises putting `NOT NULL` on the column instead [S21].
  - In practice, "referential integrity constraints and stored procedures are rarely used" in the 10 studied open-source applications [S16].

### T7. Temporal and bitemporal tables

- **What it is.** Snodgrass separates valid time (when a fact is true in the real world) from transaction time (when the database recorded it). A bitemporal table records both [S11]. He notes that plain `UNIQUE`, `PRIMARY KEY` and `FOREIGN KEY` are "inadequate for time-varying tables" and defines sequenced keys: a key that holds at every point in time [S11]. SQL:2011 adds periods, application-time period tables, system-versioned tables and `UPDATE`/`DELETE ... FOR PORTION OF` [S12]. PostgreSQL 19 supports `PRIMARY KEY (..., col WITHOUT OVERLAPS)` and temporal foreign keys with `PERIOD`. The referenced row must exist "for its entire duration" [S20].
- **When to use it.** When the product must answer "what was true at time t" or "what did we believe at time t": prices, contracts, entitlements, audit, corrections.
- **Growth.** History is kept as new rows, not updates. New attributes can be added without losing the past values of other attributes.
- **Contraction.** Deprecation is an end date on a period, not a delete. Reads at any past time still return the old value. Physical removal can happen later, after a retention period.
- **Costs.** Every key, foreign key and query must handle periods [S11]. PostgreSQL temporal foreign keys do not support `CASCADE`, `SET NULL`, `SET DEFAULT` or `RESTRICT` actions [S20]. Product support differs. SQL:2011 notes that commercial adoption of temporal research "has been rather slow" [S12].

### T8. Sixth normal form (6NF)

- **What it is.** A table is in 6NF if it satisfies no nontrivial join dependencies at all. In practice each table holds a key plus at most one non-key attribute [S5]. Date, Darwen and Lorentzos introduce it in their work on temporal data [S5][S6].
- **When to use it.** When attributes change at different times and the history of each must be kept. Darwen calls 6NF "possibly a bad idea" for current-only data, but "a positively good idea when we temporalize the database" [S5].
- **Growth.** A new attribute is a new table. No existing table changes.
- **Contraction.** An attribute is retired by no longer writing to its table. Its history stays readable.
- **Costs.** Many tables and many joins. Darwen asks what constraints must be declared to keep the decomposed tables consistent, which is extra work [S5].

### T9. Anchor Modeling

- **What it is.** A 6NF-based method with 4 constructs: anchors (entity identities), attributes (one table each, optionally historized), ties (relationships) and knots (shared fixed value sets) [S7]. Published by Rönnbäck et al. at ER 2009 and in Data & Knowledge Engineering 2010 [S7].
- **When to use it.** Data warehouses and other stores whose environment is "in constant change" but which must offer "a stable and consistent interface" [S7].
- **Growth.** "Changes in a data warehouse environment only require extensions, not modifications." All earlier schema versions are "available as subsets of the current schema", so existing applications need no immediate change [S7].
- **Contraction.** Old versions stay valid subsets, so a reader of an old version keeps working while an attribute or tie is retired. Updates are replaced by inserts, which removes row locking on writes [S7].
- **Costs.** Many tables. The authors add views and functions (latest, point-in-time, interval) because of "the large number of tables" [S7]. The key of each entity repeats in many tables and increases total size [S7]. The authors' lab tests show anchor databases faster than a single wide table in many cases, because of table elimination, but they rely on the optimizer to remove unused joins [S7].

### T10. Data Vault

- **What it is.** Hubs hold business keys. Links hold relationships between hubs, always many-to-many. Satellites hold descriptive attributes with a load date and a record source [S8][S9]. Data Vault 2.0 is described by Linstedt and Olschimke [S10].
- **When to use it.** Integration of many source systems that change, with full audit of every change [S8].
- **Growth.** A new source or attribute group becomes a new satellite. A change in relationship cardinality needs no change, because every link is many-to-many [S8]. A new relationship is a new link without changes to hubs [S8].
- **Contraction.** A source that is removed stops loading its satellite. Its history stays for audit [S8].
- **Costs.** In the ER 2019 assessment, Data Vault had a "very large" number of tables, "many JOINS" and only "medium" understandability, against dimensional modeling [S8]. A one-to-one relationship still gets its own link table [S8].

### T11. Entity-attribute-value (EAV)

- **What it is.** One row per (entity, attribute, value) instead of one column per attribute.
- **When to use it.** Only for attributes that are sparse (many possible, few used per entity), numerous and volatile, such as clinical data across many specialties. "If neither sparseness nor volatility exists", use normal columns [S13].
- **Growth.** A new attribute is a metadata row, with no DDL.
- **Contraction.** An attribute is retired in metadata. No column drop is needed.
- **Costs.** "EAV systems trade off simplicity in the physical and logical structure of the data for complexity in their metadata" [S13]. Attribute-centric queries ran 3 to 12 times slower in the authors' benchmark. Database-level constraints and typing work poorly [S13]. Karwin lists EAV as a logical design antipattern [S29]. Mitigations: a mixed schema with normal tables for dense data, one value table per data type, and a well-designed metadata layer [S13].

### T12. JSON columns (PostgreSQL `jsonb`, MySQL `JSON`)

- **What it is.** A typed document column inside a relational row.
- **When to use it.** For data with fluid requirements, or data that is one atomic unit for the business. PostgreSQL: documents should "represent an atomic datum that business rules dictate cannot reasonably be further subdivided" [S18]. Use `jsonb` unless key order must be preserved [S18].
- **Growth.** A new key in the document needs no DDL. "It is quite possible for both approaches to co-exist" in one application [S18].
- **Contraction.** Keys can be ignored and then removed by a backfill. A key that proves stable can be promoted to a real column, and indexed through a generated column on the way [S23].
- **Costs.**
  - PostgreSQL recommends that documents "have a somewhat fixed structure" even when flexibility is the goal [S18].
  - Any update locks the whole row, so large documents increase contention [S18].
  - MySQL: "JSON columns cannot be indexed directly". Index a generated column or a functional index instead [S23].
  - Constraints and foreign keys inside a document are weaker than column constraints. No source found for a measured comparison.

### T13. Multi-tenant layouts

- **What it is.** 3 main layouts:

| Layout | Isolation | Cost per tenant | Per-tenant schema change | Main risk |
|---|---|---|---|---|
| Shared tables with a tenant id column | Low; needs row-level security [S22][S24] | Lowest [S24] | Hard [S14] | Noisy neighbors, data leaks across tenants [S24] |
| Schema (private tables) per tenant | Medium | Medium | Easy | Table count: on DB2 V9.1, performance "begins to degrade beyond about 50,000 tables" [S14] |
| Database per tenant | High [S24] | Higher; pools reduce it [S24] | Easy, per database [S24] | Operating many databases, many indexes [S24] |

- **When to use it.** Shared tables for many small tenants. Database per tenant for large tenants, strong isolation or per-tenant restore. A hybrid lets each tenant move between shared and dedicated databases [S24].
- **Growth.** Shared tables: a new tenant is new rows. Sharded shared tables add shards and move tenants between them [S24]. Database per tenant: a new tenant is a new database. Tenant-specific extensions are easy per database, and hard in shared tables; research proposes chunk tables and extension tables for this [S14].
- **Contraction.** Database per tenant: offboard or restore one tenant by dropping or restoring one database [S24]. Shared tables: per-tenant restore and removal are "more complex" and can become "unacceptably slow" [S24]. Put the tenant id first in every primary key so tenants can be moved and removed [S24].
- **Costs.** Shared tables weaken security, because access control moves to the application level [S14]. PostgreSQL row security is default-deny once enabled, but superusers, `BYPASSRLS` roles and, unless forced, table owners bypass it. Unique and foreign key checks also ignore policies [S22]. Each schema change must be applied to every tenant schema or database [S24].

## Evolution playbook

Each list follows expand, migrate, contract [S25][S26][S27]. Each step is a separate, small migration [S26]. Examples use PostgreSQL behavior [S19].

### Field (column)

**Add a field**
1. Add the column as nullable, or with a non-volatile default. No rewrite is needed [S19].
2. Deploy code that writes the column.
3. Backfill old rows in batches.
4. Add `CHECK (col IS NOT NULL) NOT VALID`, then `VALIDATE CONSTRAINT` [S19].
5. Run `SET NOT NULL`. It skips the scan because the check is valid [S19]. Drop the now-redundant check.

**Change a field (rename or type)**
1. Add a new column with the new name or type.
2. Dual write old and new columns [S25].
3. Backfill the new column. Compare old and new values.
4. Switch reads to the new column, then switch writes [S25].
5. Remove the old column in a later release (see "Remove a field").
6. Avoid in-place `ALTER COLUMN TYPE` on large tables: it rewrites the table and indexes [S19].

**Remove a field**
1. Stop all writes to the column. Optionally add a check that it stays NULL, so a missed writer fails fast.
2. Stop all reads. Confirm with query logs that nothing reads it.
3. Drop the column. Space returns as rows are updated or after a rewrite [S19].

### Entity (table)

**Add an entity**
1. Model it in the ER model and normalize it [S2][S3].
2. Create the table with a surrogate key and a unique constraint on its natural key [S2][S17].
3. Add foreign keys to it with `NOT VALID`, then validate [S19].

**Change an entity (split or merge)**
1. Create the target table or tables [S28].
2. Dual write to old and new tables. Backfill [S25].
3. Switch reads, then writes. Provide a view under the old name for readers that cannot move at once [S26].
4. Drop the old table and the view after all readers move [S26].

**Remove an entity**
1. Remove or re-point every foreign key that references it.
2. Stop writes, then reads.
3. Archive the rows if history or audit needs them. In a temporal or anchor design, close the periods instead of deleting [S7][S11].
4. Drop the table.

### Relation (relationship)

**Add a relation**
1. Model it as a relationship relation, keyed by the keys of the entities involved [S2]. Use a separate table for a many-to-many relation, or when the cardinality may change later [S8].
2. Add the foreign key `NOT VALID`, then validate [S19].

**Change a relation (for example one-to-many to many-to-many)**
1. Create a link table [S2][S8].
2. Dual write the old foreign key column and the link table. Backfill the link table from the column.
3. Switch reads to the link table, then writes.
4. Drop the old foreign key column.

**Remove a relation**
1. Stop writes, then reads.
2. Drop the foreign key constraint.
3. Drop the column or link table.

## Anti-patterns

| ID | Anti-pattern | Failure it causes | Source |
|---|---|---|---|
| AP1 | Repeating facts in one table (below 3NF/4NF) | Update anomalies, inconsistent copies, and loss of a fact when the last row holding it is deleted | [S3] |
| AP2 | EAV for dense, stable data | 3 to 12 times slower attribute queries, weak constraints, hard metadata | [S13][S29] |
| AP3 | Unstructured JSON documents for data the business updates in parts | Row-lock contention on every update, no direct index (MySQL) | [S18][S23] |
| AP4 | Random UUIDv4 as a clustered primary key | Random B-tree inserts, page splits, pages as low as 50% full, larger secondary indexes | [S17][S30] |
| AP5 | In-place destructive change (rename, type change, drop) while old code runs | Old readers and writers fail; downtime | [S25][S26][S27] |
| AP6 | Adding a constraint with a full scan under an exclusive lock on a large table | Blocked writes during the scan | [S19] |
| AP7 | Plain unique and foreign keys on time-varying tables | Overlapping or orphaned periods; the constraints are "inadequate" | [S11] |
| AP8 | Shared tenant tables without enforced tenant filtering | Data from one tenant visible to another | [S22][S24] |
| AP9 | Very many per-tenant tables in one database | Memory and buffer-pool pressure; DB2 degraded beyond about 50,000 tables | [S14] |
| AP10 | Polymorphic associations (one foreign key column that points to different tables) | The database cannot enforce the reference | [S29] (abstract only; title in table of contents) |

## Disputes

| ID | Question | Side A | Side B |
|---|---|---|---|
| X1 | How far to normalize | Kent: full normalization is not an obligation when performance matters [S3]. Giebler et al.: dimensional models need fewer joins and are easier to understand than Data Vault [S8]. | Rönnbäck et al.: their tests show "a high degree of normalization is not necessarily detrimental to performance", and often better, through table elimination [S7]. |
| X2 | Where 6NF belongs | Darwen: 6NF is "possibly a bad idea" for current-only data [S5]. | Anchor Modeling applies 6NF to all data to get non-destructive evolution [S7]. |
| X3 | Natural or surrogate keys | Chen: "we usually choose a semantically meaningful key" [S2]. | Chen also allows an artificial key for simplicity [S2]. The refactoring catalog contains moves in both directions [S28]. No source found with measured evidence for either default. |
| X4 | UUIDv7 or UUIDv4 | RFC 9562: time-ordered UUIDs fix index locality [S17][S30]. | RFC 9562: timestamps leak creation order; use UUIDv4 for any security use [S17]. |
| X5 | EAV and generic structures | Dinu and Nadkarni: EAV is right for sparse, volatile attributes with a metadata layer [S13]. | Karwin lists EAV as an antipattern [S29]. PostgreSQL advises a "somewhat fixed structure" even for JSON [S18]. |
| X6 | Anchor Modeling or Data Vault | Nogueira et al.: the two are "very close"; anchor has easier, non-destructive evolution [S9]. | Nogueira et al.: anchor needs a larger number of objects [S9]. Giebler et al. found Data Vault works across several domains [S8]. |
| X7 | Many databases or shared tables | Aulbach et al.: per-tenant tables degrade beyond about 50,000 tables on one server [S14]. | Microsoft: database per tenant is practical at "well over 100,000 databases" with fleet management tools [S24]. These measure different things: tables in one database against databases in a managed service. |
| X8 | Declarative referential integrity | PostgreSQL provides staged, low-lock foreign keys and checks [S19][S20]. | Qiu et al.: referential integrity constraints are "rarely used" in 10 large open-source applications [S16]. The source does not say whether this caused defects. |

## Bibliography

Tiers: 1 foundational paper, 2 peer-reviewed, 3 preprint, 4 book or book author material, 5 engineering blog, vendor documentation or standard.

| ID | Citation | Tier | Status |
|---|---|---|---|
| S1 | E. F. Codd. "A Relational Model of Data for Large Shared Data Banks." Communications of the ACM 13(6), 377–387, 1970. https://doi.org/10.1145/362384.362685 (copy read: https://www.engineering.upenn.edu/~zives/03f/cis550/codd.pdf) | 1 | opened |
| S2 | P. P. Chen. "The Entity-Relationship Model: Toward a Unified View of Data." ACM Transactions on Database Systems 1(1), 9–36, 1976. https://doi.org/10.1145/320434.320440 (copy read: https://www.comp.nus.edu.sg/~lingtw/papers/tods76.chen.pdf) | 1 | opened |
| S3 | W. Kent. "A Simple Guide to Five Normal Forms in Relational Database Theory." Communications of the ACM 26(2), 120–125, 1983. https://doi.org/10.1145/358024.358054 (copy read: https://www.bkent.net/Doc/simple5.htm) | 2 | opened |
| S4 | R. Fagin. "Multivalued Dependencies and a New Normal Form for Relational Databases." ACM Transactions on Database Systems 2(3), 262–278, 1977. https://doi.org/10.1145/320557.320571 (copy read: https://www.comp.nus.edu.sg/~lingtw/papers/fagin.pdf) | 1 | opened |
| S5 | H. Darwen. "Temporal Data and The Relational Model." Lecture notes for C. J. Date, An Introduction to Database Systems, 8th ed., University of Warwick, 2004. https://www.dcs.warwick.ac.uk/~hugh/TTM/TemporalData.Warwick.pdf | 4 | opened |
| S6 | C. J. Date, H. Darwen, N. Lorentzos. Time and Relational Theory: Temporal Databases in the Relational Model and SQL, 2nd ed. Morgan Kaufmann, 2014 (1st ed. Temporal Data and the Relational Model, 2002). ISBN 978-0-12-800631-3. https://shop.elsevier.com/books/time-and-relational-theory/date/978-0-12-800631-3 | 4 | abstract only |
| S7 | L. Rönnbäck, O. Regardt, M. Bergholtz, P. Johannesson, P. Wohed. "Anchor Modeling – Agile Information Modeling in Evolving Data Environments." Data & Knowledge Engineering 69(12), 1229–1253, 2010 (extends the ER 2009 paper). https://doi.org/10.1016/j.datak.2010.10.002 (preprint read: https://www.anchormodeling.com/wp-content/uploads/2011/05/Anchor-Modeling.pdf) | 2 | opened |
| S8 | C. Giebler, C. Gröger, E. Hoos, H. Schwarz, B. Mitschang. "Modeling Data Lakes with Data Vault: Practical Experiences, Assessment, and Lessons Learned." Proc. 38th International Conference on Conceptual Modeling (ER 2019), Springer, 2019. https://www.ipvs.uni-stuttgart.de/departments/as/publications/giebleca/19_dataVault_ER.pdf | 2 | opened |
| S9 | I. D. Nogueira, M. Romdhane, J. Darmont. "Modeling Data Lake Metadata with a Data Vault." arXiv:1807.04035, 2018. https://arxiv.org/abs/1807.04035 | 3 | opened |
| S10 | D. Linstedt, M. Olschimke. Building a Scalable Data Warehouse with Data Vault 2.0. Morgan Kaufmann, 2015. ISBN 978-0-12-802510-9. https://shop.elsevier.com/books/building-a-scalable-data-warehouse-with-data-vault-20/linstedt/978-0-12-802510-9 | 4 | abstract only |
| S11 | R. T. Snodgrass. Developing Time-Oriented Database Applications in SQL. Morgan Kaufmann, 1999. https://www2.cs.arizona.edu/~rts/tdbbook.pdf | 4 | opened |
| S12 | K. Kulkarni, J.-E. Michels. "Temporal Features in SQL:2011." ACM SIGMOD Record 41(3), 34–43, 2012. https://doi.org/10.1145/2380776.2380786 (copy read: https://sigmodrecord.org/publications/sigmodRecord/1209/pdfs/07.industry.kulkarni.pdf) | 2 | opened |
| S13 | V. Dinu, P. Nadkarni. "Guidelines for the Effective Use of Entity-Attribute-Value Modeling for Biomedical Databases." International Journal of Medical Informatics 76(11–12), 769–779, 2007. https://doi.org/10.1016/j.ijmedinf.2006.09.023 | 2 | opened |
| S14 | S. Aulbach, T. Grust, D. Jacobs, A. Kemper, J. Rittinger. "Multi-Tenant Databases for Software as a Service: Schema-Mapping Techniques." Proc. ACM SIGMOD 2008, 1195–1206. https://doi.org/10.1145/1376616.1376736 (copy read: https://db.in.tum.de/research/publications/conferences/sigmod2008-mtd.pdf) | 2 | opened |
| S15 | C. A. Curino, H. J. Moon, C. Zaniolo. "Graceful Database Schema Evolution: the PRISM Workbench." PVLDB 1(1), 761–772, 2008. https://doi.org/10.14778/1453856.1453939 (copy read: https://www.vldb.org/pvldb/vol1/1453939.pdf) | 2 | opened |
| S16 | D. Qiu, B. Li, Z. Su. "An Empirical Analysis of the Co-evolution of Schema and Code in Database Applications." Proc. ESEC/FSE 2013, 125–135. https://doi.org/10.1145/2491411.2491431 (copy read: https://www.cs.ucdavis.edu/~su/publications/fse13-db-study.pdf) | 2 | opened |
| S17 | K. Davis, B. Peabody, P. Leach. "Universally Unique IDentifiers (UUIDs)." RFC 9562, IETF, May 2024. https://www.rfc-editor.org/rfc/rfc9562 | 5 | opened |
| S18 | PostgreSQL Global Development Group. "JSON Types." PostgreSQL 19 Documentation, section 8.14. https://www.postgresql.org/docs/current/datatype-json.html | 5 | opened |
| S19 | PostgreSQL Global Development Group. "ALTER TABLE." PostgreSQL 19 Documentation. https://www.postgresql.org/docs/current/sql-altertable.html | 5 | opened |
| S20 | PostgreSQL Global Development Group. "CREATE TABLE." PostgreSQL 19 Documentation. https://www.postgresql.org/docs/current/sql-createtable.html | 5 | opened |
| S21 | PostgreSQL Global Development Group. "CREATE DOMAIN." PostgreSQL 19 Documentation. https://www.postgresql.org/docs/current/sql-createdomain.html | 5 | opened |
| S22 | PostgreSQL Global Development Group. "Row Security Policies." PostgreSQL 19 Documentation, section 5.10. https://www.postgresql.org/docs/current/ddl-rowsecurity.html | 5 | opened |
| S23 | Oracle. "Secondary Indexes and Generated Columns." MySQL 8.4 Reference Manual, section 15.1.20.9. https://dev.mysql.com/doc/refman/8.4/en/create-table-secondary-indexes.html | 5 | opened |
| S24 | Microsoft. "Multitenant SaaS Patterns – Azure SQL Database." Microsoft Learn, updated 2025. https://learn.microsoft.com/en-us/azure/azure-sql/database/saas-tenancy-app-design-patterns | 5 | opened |
| S25 | J. Xu. "Online Migrations at Scale." Stripe Engineering Blog, 2 February 2017. https://stripe.com/blog/online-migrations | 5 | opened |
| S26 | P. Sadalage, M. Fowler. "Evolutionary Database Design." martinfowler.com, May 2016 (first version 2003). https://martinfowler.com/articles/evodb.html | 5 | opened |
| S27 | D. Sato. "ParallelChange." martinfowler.com, 13 May 2014. https://martinfowler.com/bliki/ParallelChange.html | 5 | opened |
| S28 | S. W. Ambler, P. J. Sadalage. Refactoring Databases: Evolutionary Database Design. Addison-Wesley, 2006. Catalog read at https://databaserefactoring.com/ | 4 | opened (catalog site only, not the book) |
| S29 | B. Karwin. SQL Antipatterns, Volume 1: Avoiding the Pitfalls of Database Programming. Pragmatic Bookshelf, 2022. https://pragprog.com/titles/bksap1/sql-antipatterns-volume-1/ | 4 | abstract only (table of contents) |
| S30 | B. Morrison II. "The Problem with Using a UUID Primary Key in MySQL." PlanetScale Blog, 19 March 2024. https://planetscale.com/blog/the-problem-with-using-a-uuid-primary-key-in-mysql | 5 | opened |
| S31 | R. J. Wieringa, W. de Jonge. "Object Identifiers, Keys, and Surrogates: Object Identifiers Revisited." Theory and Practice of Object Systems 1(2), 101–114, 1995. https://research.utwente.nl/en/publications/object-identifiers-keys-and-surrogates-object-identifiers-revisit/ | 2 | abstract only |

Counts: 31 sources. Tier 1, 2 or 3: 13 (S1, S2, S3, S4, S7, S8, S9, S12, S13, S14, S15, S16, S31). Opened: 27. Abstract only: 4 (S6, S10, S29, S31).
