# Relational schema evolution and migration

Research report. Question: which published techniques let a relational schema grow and contract as a product changes, without downtime or data loss?

Terms used in this report:

- **Growth**: add entities, attributes, relations, access patterns or tenants.
- **Contraction**: deprecate, remove, merge or split them without downtime or data loss.
- **Transition period**: the time when the old and the new schema both work.

## Summary

Schemas change often, mostly by addition, and old central tables almost never get removed [S4][S7][S8]. Each schema change costs about 10 to 100 lines of application code [S7]. So the cost of a schema is set by how cheaply it can change, not by how good its first version is.

The 5 most important techniques:

1. **Expand and contract (parallel change)** with an explicit transition period (T1).
2. **Dual write, backfill, verify, then switch reads** for any change that moves data (T2).
3. **Ignore, then drop, across separate releases** for every removal (T3).
4. **Online schema change** through native instant or lock-light DDL first, and shadow-table tools second (T4, T5).
5. **Versioned schemas through views** so old and new clients read the same data at once (T6).

## Techniques

Each technique has 5 parts: what it is, when to use it, growth, contraction, and costs. Source ids point to the Bibliography.

### T1. Expand and contract (parallel change)

- **What it is.** A breaking change is split into 3 phases. Expand: add the new structure next to the old one. Migrate: move every reader and writer to the new structure. Contract: remove the old structure [S15]. Ambler and Sadalage call the middle phase the transition (deprecation) period. During it, "scaffolding" such as synchronizing triggers keeps both schemas consistent [S13]. Sadalage and Fowler state that most database refactorings follow this pattern [S14][S15].
- **When to use it.** For every change that an old reader or writer cannot tolerate: rename, type change, split, merge, move a column, add a NOT NULL constraint. A purely additive change (a new nullable column or a new table) needs only the expand phase, because old code ignores it [S14].
- **Growth.** The expand phase is pure growth. New tables and columns go in without a break.
- **Contraction.** The contract phase is the only safe point to remove anything. It runs only after evidence shows that no client still uses the old structure [S13][S16].
- **Costs.** The transition period can last several quarters or years when many applications share the database. A single application team may need only days [S13]. Scaffolding adds complexity. If the contract phase never runs, the schema ends up worse than before [S15].
- **Sources.** S13, S14, S15, S19, S26.

### T2. Dual write, backfill, verify, switch

- **What it is.** Stripe's 4 steps: (1) write to the old and the new store, (2) move reads to the new store, (3) move writes to only the new store, (4) remove the old data and code [S16]. Existing rows get a backfill. Stripe migrated rows lazily on update and found the rest with offline jobs on database snapshots [S16]. Both Stripe and Notion compared old and new reads in production before the switch. Stripe used GitHub's Scientist library. Notion used "dark reads" and sampled ID range comparisons, written by a different person from the migration code [S16][S24].
- **When to use it.** When data moves to a new shape or a new location: a split table, a new relation table, a new shard layout, a new store.
- **Growth.** It adds a new entity or a new partitioning (for example tenants by workspace ID [S24]) while the old path still serves traffic.
- **Contraction.** Step 4 is a controlled removal. Stripe made access to the deprecated field raise a hard error to prove that no code still used it, then emptied it lazily [S16].
- **Costs.** Write cost doubles during the migration. A catch-up step can become the bottleneck: Notion still needed a 5-minute maintenance window for the switch [S24]. Notion rejected logical replication because it could not keep up with their write volume [S24].
- **Sources.** S16, S24.

### T3. Ignore, then drop, in separate releases

- **What it is.** A removal is split across releases. GitLab's column procedure: release M marks the column as ignored in the ORM model and removes all code references. Release M+1 drops the column in a post-deploy migration. Release M+2 removes the ignore rule. GitLab states that ignoring and dropping must not happen in the same release [S26]. Tables follow the same idea: remove code in release M, then drop foreign keys and the table in release M+1 [S26]. Ambler and Sadalage mark the old column with a removal date [S13].
- **When to use it.** For every column or table removal in a system with rolling deploys, ORMs that cache the schema, or other readers.
- **Growth.** Not a growth technique.
- **Contraction.** This is the core contraction technique. It turns a destructive change into a sequence of safe deploys.
- **Costs.** At least 2 releases for every removal. Dead columns stay on disk during the window. In PostgreSQL, `DROP COLUMN` does not rewrite the table and does not free space until rows are rewritten [S22].
- **Sources.** S13, S22, S26.

### T4. Native online and lock-light DDL

- **What it is.** Use the operations that the database engine runs without a table copy or a long lock. MySQL 8.0 adds, drops and renames columns with `ALGORITHM=INSTANT`, and adds secondary indexes in place with concurrent DML. A column type change still needs `ALGORITHM=COPY` and blocks DML [S21]. In PostgreSQL, `ADD COLUMN` with a non-volatile default does not rewrite the table. `ADD CONSTRAINT ... NOT VALID` followed by `VALIDATE CONSTRAINT` checks existing rows under a weaker lock. A valid `CHECK (col IS NOT NULL)` lets `SET NOT NULL` skip its table scan [S22].
- **When to use it.** As the first choice for any DDL. Check the engine documentation for the exact operation and version.
- **Growth.** New columns, indexes and constraints arrive with no downtime.
- **Contraction.** Instant drops (MySQL) and metadata-only drops (PostgreSQL) make the final step of T3 cheap.
- **Costs.** The rules depend on the engine and version. Most `ALTER TABLE` forms in PostgreSQL take an `ACCESS EXCLUSIVE` lock unless the documentation says otherwise, and rewriting forms are not MVCC-safe [S22]. GitHub reported that MySQL's native online DDL could not be throttled or safely interrupted [S17].
- **Sources.** S17, S21, S22.

### T5. Shadow-table online schema change tools

- **What it is.** The tool creates a copy of the table with the new schema, copies rows in chunks, keeps the copy current, and swaps the tables at the end. Tools differ in how they capture concurrent writes:
  - **Triggers.** pt-online-schema-change [S18], Facebook OSC and LHM (used by Shopify) [S27][S28].
  - **Binary log.** gh-ost reads the MySQL binlog, has no triggers, can pause fully, and can run a full test migration on a replica [S17].
  - **Replication stream.** Vitess runs `ALTER TABLE` through VReplication, schedules migrations per shard, and keeps artifacts for 24 hours so that a migration can be reverted [S20].
- **When to use it.** When the engine cannot do the change online (for example a MySQL type change [S21]), or when the change must be throttled against replica lag and load.
- **Growth.** Any column, index or type change on a large, hot table.
- **Contraction.** Drops and type narrowing on large tables. Vitess renames a dropped table and destroys it later, so a drop can be reverted for a time [S20].
- **Costs.** Trigger-based tools add work to every write, compete for locks, and cannot pause [S17]. pt-osc needs a primary or unique key, has limits with foreign keys and existing triggers, and refuses a NOT NULL column without a default [S18]. Shopify found that adding a UNIQUE index through a shadow table silently loses rows when duplicates exist [S27]. Facebook's MyRocks engine had no online DDL in 2016 [S29].
- **Sources.** S17, S18, S20, S27, S28, S29.

### T6. Versioned schemas through views

- **What it is.** Each schema version is a set of views over 1 physical schema. Writes through any version reach the same data. Roddick defines schema versioning as access to all data through user-definable version interfaces, and names view creation as one way to give concurrent versions [S2]. pgroll serves each version as a PostgreSQL schema of views. Clients pick a version with `search_path`. Triggers copy writes between old and new columns, and `rollback` drops the new version [S19]. InVerDa generates all views and triggers from a bidirectional evolution language (BiDEL) [S10]. Sadalage and Fowler use a view under the old table name during a rename [S14].
- **When to use it.** When old and new application versions run at the same time (rolling deploy, mobile clients, other teams' services), or when a rollback must be instant.
- **Growth.** A new version can add or reshape structure while the old version stays live.
- **Contraction.** Removal becomes "drop an old version", after its clients move. pgroll's `complete` removes the old schema and the extra columns [S19].
- **Costs.** Handwritten delta code is hard to write and maintain. For one scenario, InVerDa needed 3 lines of BiDEL where SQL needed 359 lines [S10]. Generated delta code was up to 4% slower than hand-optimized code, and a read through a non-materialized version was up to 2 times slower [S10]. pgroll triggers and backfills run during the whole active migration [S19].
- **Sources.** S2, S10, S11, S14, S19.

### T7. Schema modification operators (SMOs) and query rewriting

- **What it is.** A schema change is written as a sequence of declarative operators, such as ADD COLUMN, DROP COLUMN, RENAME, MERGE TABLE, DISTRIBUTE TABLE, COPY COLUMN [S4]. PRISM uses SMOs to migrate data and to rewrite old queries for the new schema. PRISM++ adds integrity constraint operators (ICMOs) and rewrites old updates too [S5][S6].
- **When to use it.** As a vocabulary for migration review and tooling: it makes each step's information loss visible. Full automatic rewriting is a research system, not a mainstream product.
- **Growth.** ADD and DISTRIBUTE operators describe growth precisely.
- **Contraction.** MERGE, DROP and COPY describe contraction, and PRISM++ shows which steps lose information [S5].
- **Costs.** Query rewriting added 1 ms per statement in the PRISM++ tests (1.3% to 4.6% of execution time) [S5]. Before PRISM++, over 18% of Wikipedia's evolution steps had errors that an automatic tool can detect [S5].
- **Sources.** S4, S5, S6.

### T8. Eager versus lazy data conversion

- **What it is.** Eager conversion changes all data when the schema changes. Lazy conversion changes a row only when it is used. A third option converts at read time only and never stores the change [S2].
- **When to use it.** Lazy for very large tables and rarely touched rows. Eager when later reads must be fast or when the old shape must disappear by a date.
- **Growth.** Lazy conversion makes a new attribute or shape available at once.
- **Contraction.** Lazy conversion lets a schema change be withdrawn with no data effect [S2]. A final eager sweep is still needed before removal: Stripe combined lazy migration with an offline job to find the remaining rows [S16].
- **Costs.** Read-time conversion makes the database more complex over time, and it must be cleaned at quiet points [S2].
- **Sources.** S2, S16.

### T9. Domain boundaries and partition-ready keys

- **What it is.** Group tables into domains before data has to move. GitHub listed every table in a schema domain file and added linters that flag joins and transactions across domains [S25]. Figma grouped tables that share a shard key into "colos", and first sharded logically through views before it moved data physically [S23]. Notion chose the workspace ID as shard key and used 480 logical shards so that hosts can grow in small steps [S24].
- **When to use it.** As soon as one database holds several product areas, or a tenant key exists. Notion's lesson is to shard earlier [S24].
- **Growth.** New tenants and new capacity: GitHub moved 130 core tables out of 1 cluster and halved the load per host [S25].
- **Contraction.** A domain with no cross-domain joins can be split off, merged, or retired as a unit.
- **Costs.** After sharding, foreign keys and globally unique indexes are not enforced by the database, schema changes must run on all shards, and transactions can partly commit [S23]. Notion wished it had used a combined primary key, so that it did not have to pass the partition key through the application [S24].
- **Sources.** S23, S24, S25.

### T10. Defensive schemas and defensive application code

- **What it is.** Write code that survives schema growth, and keep database access in 1 layer. Stonebraker et al. name defensive schemas and defensive application code as 2 tactics against "database decay" [S12]. One example of defensive code: never use `SELECT *` [S12]. Sadalage and Fowler require a separate data access layer [S14]. Codd defined data independence as the independence of programs from "growth in data types and changes in data representation" [S1].
- **When to use it.** Always. It lowers the cost of every later technique.
- **Growth.** New columns do not break readers that name their columns.
- **Contraction.** A single access layer is the place to find every user of a column. Co-change mining of version history found useful co-changed code for over 70% of schema revisions [S7].
- **Costs.** Discipline in code review. No source found that measures this cost.
- **Sources.** S1, S7, S12, S14.

### T11. Migrations as code, with automatic safety checks

- **What it is.** Every schema change is a versioned migration script in the same repository as the code, applied by CI and by every developer's own database [S14]. Migration services add rules. Shopify runs hundreds of migrations each week, and its service blocks a NOT NULL column without a default, column renames, incompatible type changes, and migrations that touch more than 1 table [S28].
- **When to use it.** Always.
- **Growth.** Small, frequent migrations keep each change easy to review [S14].
- **Contraction.** Rules force removals and renames into the T1 and T3 sequences.
- **Costs.** Tooling to build and run. Rules can block a legitimate change, which then needs a manual path.
- **Sources.** S14, S28.

### T12. Design for rigidity in early, central tables

- **What it is.** An empirical finding, used as a design rule. In 8 open-source databases, most tables are rigid (no schema change) or quiet. Wide tables survive and are rarely removed. Removed tables are mostly young, quiet, and short-lived. The authors call this "gravitation to rigidity" and explain it by the number of queries that depend on a table [S8]. In 10 applications, 80% of schema changes hit 20% to 30% of the tables, and nearly 40% of tables never changed. 7 of 10 schemas reached 60% of their maximum size in the first 20% of the project's life [S7].
- **When to use it.** When you design the first tables of a product.
- **Growth.** Expect most growth to come as new columns and tables. In Wikipedia, ADD COLUMN was 38.7% of all operators and CREATE TABLE 8.9% [S4].
- **Contraction.** Expect old, wide tables to be very hard to remove. Plan their deprecation path, or keep new concepts in new tables.
- **Costs.** Over-design of early tables is a risk. No source found that measures it.
- **Sources.** S3, S4, S7, S8, S9.

## Evolution playbook

Each list is in deploy order. "Release" means one production deploy of all clients that read the schema. Apply T4 or T5 for each DDL step on a large table.

### Field (column)

**Add a field**

1. Add the column as nullable, or with a non-volatile default [S22][S27].
2. Deploy code that writes the field.
3. Backfill old rows in batches, or lazily [S2][S16].
4. If the field is required: add `CHECK (col IS NOT NULL) NOT VALID`, run `VALIDATE CONSTRAINT`, then `SET NOT NULL` [S22].
5. Deploy code that reads the field.

**Change a field (rename or change type)**

1. Add the new column (expand) [S15].
2. Keep both columns in sync with triggers or dual writes [S13][S26].
3. Backfill the new column from the old one.
4. Move all reads to the new column. Compare old and new reads first [S16].
5. Move all writes to the new column.
6. Remove the old column with "Remove a field" below.
7. Option: run steps 1 to 3 with a view-based tool, so old clients keep the old name [S19].

**Remove a field**

1. Remove all code references and mark the column as ignored in the ORM (release M) [S26].
2. Make any remaining access fail loudly in tests or production, so hidden users show up [S16].
3. Wait out the transition period that dependent clients need [S13].
4. Drop the column in a post-deploy migration (release M+1) [S26].
5. Remove the ignore rule (release M+2) [S26].

### Entity (table)

**Add an entity**

1. Create the table. Put it in a domain and pick its tenant or shard key now [S23][S25].
2. Deploy code that writes it, then code that reads it.

**Change an entity (split, merge, move)**

1. Create the new table or tables [S15].
2. Dual write to old and new [S16][S24].
3. Backfill the history, and verify by sampled comparison and by dark reads [S24].
4. Switch reads, then switch writes [S16].
5. Remove the old table with "Remove an entity" below.

**Remove an entity**

1. Remove all code that uses the table (release M) [S26].
2. Drop each foreign key that points at it, in separate migrations (release M+1) [S26].
3. Drop the table in a later migration. With Vitess, the drop is a rename with later destruction, so it can be reverted for a time [S20].
4. Record the removed table, for example in a deleted-tables list [S26].

### Relation

**Add a relation**

1. Add the foreign key column as nullable, and backfill it.
2. Add the foreign key with `NOT VALID`, then `VALIDATE CONSTRAINT` [S22].
3. In a sharded schema, keep the relation inside 1 colo or domain. Otherwise the database cannot enforce it [S23].

**Change a relation (for example 1-to-many into many-to-many)**

1. Create the join table.
2. Dual write the old foreign key and the join table rows [S16].
3. Backfill the join table from the old foreign key, and verify.
4. Move reads, then writes, to the join table.
5. Remove the old foreign key column with "Remove a field".

**Remove a relation**

1. Remove code that follows the relation.
2. Drop the foreign key constraint in its own migration [S26].
3. Drop the column with "Remove a field".

## Anti-patterns

| Anti-pattern | Failure it causes | Source |
|---|---|---|
| Drop a column in the same release that stops using it | Running instances with a cached schema fail on the missing column | S26 |
| Rename a column in place | Old readers and downstream consumers break | S28, S26 |
| Add a NOT NULL column without a default | Writes fail during an online migration, or the column fills with implicit values | S27, S18 |
| Add a UNIQUE index through a shadow table without a duplicate check | Rows are silently lost | S27 |
| Change a MySQL column type with plain `ALTER TABLE` on a large table | Full table copy that blocks DML | S21 |
| Use trigger-based migration on a hot table | Extra load and lock contention on every write; the migration cannot pause | S17 |
| Skip the contract phase | Old and new structures stay forever, and the schema is worse than before | S15 |
| Handwritten delta code for each version | Every physical change forces a rewrite of all views and triggers | S10 |
| `SELECT *` in application code | Code breaks when columns are added or removed | S12 |
| Avoid schema changes and patch data instead | "Database decay": the schema drifts from its design | S12 |
| Shard late | Fewer migration options under load, and a forced maintenance window | S24 |
| Apply ad hoc DDL outside migrations | Instances diverge, and changes are not reviewed or repeatable | S14 |

## Disputes

1. **Do schemas change a lot or a little?** Qiu et al. find that schemas evolve frequently, with about 65 atomic changes per release [S7]. Vassiliadis et al. find that most tables are rigid or quiet, and call it "gravitation to rigidity" [S8]. Both are true at different levels: change concentrates in a few tables [S7]. The dispute is about which number to design for.
2. **Triggers or log-based change capture?** Ambler and Sadalage, pt-osc, LHM and pgroll use triggers [S13][S18][S27][S19]. GitHub says that triggers caused outages at its scale, and built gh-ost on the binlog instead [S17].
3. **Database-level or application-level compatibility?** InVerDa, pgroll and Sadalage and Fowler keep old versions alive inside the database with views and triggers [S10][S19][S14]. Stripe, Notion and GitLab keep compatibility in application code with dual writes and ignore rules [S16][S24][S26].
4. **How long is a transition period?** Ambler and Sadalage give several quarters or years for shared databases [S13]. GitLab drops a column 1 release after it is ignored [S26]. Notion accepted a 5-minute maintenance window for the switch [S24].
5. **Foreign keys or not?** Refactoring guidance uses constraints and triggers to keep data consistent [S13]. Qiu et al. found referential integrity constraints rarely used in the 10 applications they studied [S7]. Figma cannot enforce foreign keys across shards [S23].
6. **Native online DDL or external tools?** MySQL 8.0 runs many changes instantly [S21]. GitHub built gh-ost because native online DDL could not throttle or be interrupted [S17]. Vitess wraps both behind 1 migration interface [S20].
7. **Eager or lazy conversion?** Eager conversion makes later reads fast. Lazy conversion makes the change fast and reversible but adds complexity [S2]. Stripe used both in 1 migration [S16].
8. **Normalize or design defensively?** Codd's model aims at data independence through normalized relations [S1]. Stonebraker et al. say that the traditional normal-form method leads to decay, and propose defensive schemas [S12]. The paper's tactics were read from the abstract only.

## Bibliography

Tiers: 1 foundational paper, 2 peer-reviewed paper, 3 arXiv preprint, 4 book by recognized authors, 5 engineering blog or vendor documentation. Status: `opened` means the source text was read. `abstract only` means only the abstract or a bibliographic record was read.

| Id | Citation | Tier | Status |
|---|---|---|---|
| S1 | E. F. Codd. "A Relational Model of Data for Large Shared Data Banks." Communications of the ACM 13(6), 1970. https://doi.org/10.1145/362384.362685 | 1 | opened |
| S2 | J. F. Roddick. "A Survey of Schema Versioning Issues for Database Systems." Information and Software Technology 37(7):383-393, 1995. https://www.cs.ubc.ca/~rap/teaching/534P/2011/readings/evolution.pdf | 2 | opened |
| S3 | D. I. K. Sjøberg. "Quantifying Schema Evolution." Information and Software Technology 35(1):35-44, 1993. https://doi.org/10.1016/0950-5849(93)90027-Z | 2 | abstract only |
| S4 | C. A. Curino, H. J. Moon, L. Tanca, C. Zaniolo. "Schema Evolution in Wikipedia: Toward a Web Information System Benchmark." ICEIS 2008, pp. 323-332. https://doi.org/10.5220/0001713003230332 | 2 | opened |
| S5 | C. A. Curino, H. J. Moon, A. Deutsch, C. Zaniolo. "Update Rewriting and Integrity Constraint Maintenance in a Schema Evolution Support System: PRISM++." PVLDB 4(2), 2010. https://www.vldb.org/pvldb/vol4/p117-curino.pdf | 2 | opened |
| S6 | C. Curino, H. J. Moon, A. Deutsch, C. Zaniolo. "Automating the database schema evolution process." The VLDB Journal 22:73-98, 2013. https://doi.org/10.1007/s00778-012-0302-x | 2 | abstract only |
| S7 | D. Qiu, B. Li, Z. Su. "An Empirical Analysis of the Co-evolution of Schema and Code in Database Applications." ESEC/FSE 2013. https://www.cs.ucdavis.edu/~su/publications/fse13-db-study.pdf | 2 | opened |
| S8 | P. Vassiliadis, A. V. Zarras, I. Skoulis. "Gravitating to Rigidity: Patterns of Schema Evolution -and its Absence- in the Lives of Tables." Information Systems 63:24-46, 2017. https://doi.org/10.1016/j.is.2016.06.010 | 2 | opened |
| S9 | P. Vassiliadis, A. V. Zarras. "Schema Evolution Survival Guide for Tables: Avoid Rigid Childhood and You're En Route to a Quiet Life." Journal on Data Semantics 6(4):221-241, 2017. https://doi.org/10.1007/s13740-017-0083-x | 2 | abstract only |
| S10 | K. Herrmann, H. Voigt, A. Behrend, J. Rausch, W. Lehner. "Living in Parallel Realities: Co-Existing Schema Versions with a Bidirectional Database Evolution Language." SIGMOD 2017. https://doi.org/10.1145/3035918.3064046 (preprint: https://arxiv.org/abs/1608.05564) | 2 | opened |
| S11 | K. Herrmann, H. Voigt, T. B. Pedersen, W. Lehner. "Multi-schema-version data management: data independence in the twenty-first century." The VLDB Journal 27(4):547-571, 2018. https://doi.org/10.1007/s00778-018-0508-7 | 2 | abstract only |
| S12 | M. Stonebraker, D. Deng, M. L. Brodie. "Database Decay and How to Avoid It." IEEE International Conference on Big Data, 2016. https://doi.org/10.1109/BigData.2016.7840584 | 2 | abstract only |
| S13 | S. W. Ambler, P. J. Sadalage. Refactoring Databases: Evolutionary Database Design. Addison-Wesley, 2006. Chapter 3 excerpt, "Refactoring Databases: The Process", Simple Talk, 2007. https://www.red-gate.com/simple-talk/sql/database-administration/refactoring-databases-the-process/ | 4 | opened (excerpt) |
| S14 | P. Sadalage, M. Fowler. "Evolutionary Database Design." martinfowler.com, 2016 (first version 2003). https://martinfowler.com/articles/evodb.html | 4 | opened |
| S15 | D. Sato. "Parallel Change." martinfowler.com, 2014. https://martinfowler.com/bliki/ParallelChange.html | 5 | opened |
| S16 | J. Xu. "Online migrations at scale." Stripe engineering blog, 2017. https://stripe.com/blog/online-migrations | 5 | opened |
| S17 | S. Noach. "gh-ost: GitHub's online schema migration tool for MySQL." GitHub blog, 2016. https://github.blog/news-insights/company-news/gh-ost-github-s-online-migration-tool-for-mysql/ | 5 | opened |
| S18 | Percona. "pt-online-schema-change." Percona Toolkit documentation. https://docs.percona.com/percona-toolkit/pt-online-schema-change.html | 5 | opened |
| S19 | Xata. pgroll README. https://github.com/xataio/pgroll | 5 | opened |
| S20 | Vitess. "Managed, Online Schema Changes." Vitess documentation. https://vitess.io/docs/user-guides/schema-changes/managed-online-schema-changes/ | 5 | opened |
| S21 | Oracle. "Online DDL Operations." MySQL 8.0 Reference Manual. https://dev.mysql.com/doc/refman/8.0/en/innodb-online-ddl-operations.html | 5 | opened |
| S22 | PostgreSQL Global Development Group. "ALTER TABLE." PostgreSQL documentation (current). https://www.postgresql.org/docs/current/sql-altertable.html | 5 | opened |
| S23 | S. Steele. "How Figma's databases team lived to tell the scale." Figma blog, 2024. https://www.figma.com/blog/how-figmas-databases-team-lived-to-tell-the-scale/ | 5 | opened |
| S24 | G. Fidalgo. "Herding elephants: Lessons learned from sharding Postgres at Notion." Notion blog, 2021. https://www.notion.com/blog/sharding-postgres-at-notion | 5 | opened |
| S25 | T. Maurer. "Partitioning GitHub's relational databases to handle scale." GitHub blog, 2021. https://github.blog/engineering/infrastructure/partitioning-githubs-relational-databases-scale/ | 5 | opened |
| S26 | GitLab. "Avoiding downtime in migrations." GitLab development documentation. https://docs.gitlab.com/development/database/avoiding_downtime_in_migrations/ | 5 | opened |
| S27 | S. Pérez. "Safely Adding NOT NULL Columns to Your Database Tables." Shopify Engineering, 2022. https://shopify.engineering/add-not-null-colums-to-database | 5 | opened |
| S28 | A. Chang. "Swappable migration backends in Rails." Rails at Scale (Shopify), 2025. https://railsatscale.com/2025-12-08-swappable-migration-backends-in-rails/ | 5 | opened |
| S29 | Y. Matsunobu. "MyRocks: A space- and write-optimized MySQL database." Engineering at Meta, 2016. https://engineering.fb.com/2016/08/31/core-infra/myrocks-a-space-and-write-optimized-mysql-database/ | 5 | opened |

Notes on sources:

- Facebook's own write-up of its trigger-based OnlineSchemaChange tool (engineering.fb.com, 2017) has no author, and it does not describe the mechanics. It is not cited. For Facebook OSC mechanics: no signed source found. S29 gives only the 2016 status of online DDL in MyRocks.
- Counts: 29 sources. 12 are tier 1, 2 or 3 (S1 to S12).
