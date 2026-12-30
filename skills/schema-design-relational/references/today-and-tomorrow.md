# Design for today and for tomorrow

Citations such as `[RD-S3] p. 7` name a source in `sources.md` and the page where it was read. A statement marked `(inference)` is a conclusion of the guidance, not a finding of a source.

## Design for today

Statements for correctness, performance and scale at the current size. Ids start with `DT`.

**DT1.** If the largest table holds under a few million rows and 1 host serves the load, then consider the plain normalized model (D1) with declared constraints (D12) and no sharding or history tooling. Or consider partition-ready keys now (D51) at the cost of wider keys. The schemas in Qiu et al. reached 60% of their maximum size in the first 20% of the project life in 7 of 10 projects, so the first year sets most of the shape. Sources: [RE-S7] p. 5; [RE-S24]. The size threshold is an (inference).

**DT2.** If the model is new, then consider an entity-relationship sketch before the tables: entity sets become entity tables, and relationship sets become tables keyed by the keys of the entities they join. Or consider starting from tables directly. The sketch fixes the meaning of each entity before names spread into code. Source: [RD-S2].

**DT3.** If a fact depends on only part of a composite key, or on a non-key column, then consider moving it to the table whose key it depends on (2NF, 3NF). Or consider leaving it in place with a trigger that keeps copies equal. The first removes the update anomaly. The second keeps the read shape but adds a write path. Source: [RD-S3].

**DT4.** If the application relies on a rule, then consider declaring it on the first version of the table, while the table is empty. Or consider adding it later with D13. A constraint on an empty table costs nothing to add. A constraint on a large table needs staged validation and a cleanup of old rows. Sources: [RD-S19]. The cost comparison is an (inference).

**DT5.** If the engine is MySQL InnoDB and the primary key is random, then consider a time-ordered key (D9) before data grows. Or consider keeping the random key and accepting larger indexes. The cost appears only as the table grows, and the key is the hardest thing to change later. Sources: [RD-S30][RD-S17] p. 32.

**DT6.** If a JSON column holds data the team already queries by key, then consider typed columns for those keys now (D43). Or consider generated columns for them. PostgreSQL recommends a somewhat fixed structure even for flexible documents. Sources: [RD-S18][RD-S23].

**DT7.** If tenants share tables, then consider putting the tenant id first in every primary key and every index from the first migration. Or consider adding it later. Adding it later rewrites every key and foreign key. Sources: [RD-S24]; [RE-S24].

**DT8.** If a history requirement exists at all (Q2), then consider the temporal structure in the first version (D34, D35). Or consider adding history later. Past values that were overwritten before the history table existed cannot be recovered. Source: [RD-S11]. The point about lost past values is an (inference).

## Design for tomorrow

Statements for adding, changing and removing fields, entities and relations. Each says how to keep the step reversible. Ids start with `DM`. Each step runs only after the step before it is deployed everywhere.

**DM1. Add a field.** If you add a field, then consider: add the column nullable or with a non-volatile default, deploy writers, backfill in batches or lazily, stage `NOT NULL` (D14), then deploy readers. Or consider adding it inside a JSON column first and promoting it later (D43). Reversible: until readers depend on it, dropping the new column undoes the change. Sources: [RE-S22][RE-S16][RE-S27]; [RD-S19].

**DM2. Rename or retype a field.** If you rename or retype a field, then consider expand, migrate, contract (D19 option A): new column, dual write, backfill, compare reads, switch reads, switch writes, then DM3 for the old column. Or consider pgroll views so old clients keep the old name (D19 option B). Reversible: until the contract step, reads can switch back to the old column. Sources: [RE-S15][RE-S13][RE-S16][RE-S19].

**DM3. Remove a field.** If you remove a field, then consider: remove code references and ignore it in the ORM (release M), make leftover access fail loudly, wait the transition period, drop it (release M+1), and remove the ignore rule (release M+2). Or consider a rename first and a drop later. Reversible: until the drop, re-adding the reference restores the field. After the drop, only a backup or a rename-then-destroy window (D27) restores it. Sources: [RE-S26][RE-S16][RE-S13][RE-S20].

**DM4. Add an entity.** If you add an entity, then consider a new table in a named domain, with a surrogate key, a `UNIQUE` natural key and its tenant or shard key (D6, D46, D50). Or consider a new attribute group on an existing table (D28 warns against this for old, wide tables). Reversible: a new table with no readers drops cleanly. Sources: [RD-S2][RD-S17]; [RE-S23][RE-S25].

**DM5. Split or merge entities.** If you split or merge entities, then consider: create the target tables, dual write, backfill each row that is missing or differs from the old shape, verify by a null-safe comparison of every row and dark reads (a sample is not a proof, which is a rule of horch and not a finding of a source), switch reads, switch writes, keep a view under the old name for slow readers, then drop the old table and view. Or consider an SMO-based plan (`DECOMPOSE TABLE`, `MERGE TABLE`) as the review vocabulary to show which step loses information. Reversible: until the old table drops, reads can switch back. A merge with a `UNIQUE` index added through a shadow tool can lose rows silently (D32), so check duplicates first. Sources: [RE-S16][RE-S24][RE-S4][RE-S27]; [RD-S15][RD-S26][RD-S28].

**DM6. Remove an entity.** If you remove an entity, then consider: remove code (release M), drop each foreign key that points at it in its own migration (release M+1), drop the table in a later migration, and record it in a deleted-tables list. Or consider closing its periods in a temporal or anchor model instead (D27 option B). Reversible: rename-then-destroy (Vitess) or an archive table keeps a recovery window. Sources: [RE-S26][RE-S20]; [RD-S7][RD-S11].

**DM7. Add a relation.** If you add a relation, then consider a nullable foreign key column, a backfill, then the constraint `NOT VALID` and `VALIDATE` (D13). Or consider a link table when the cardinality may change (D24). In a sharded schema, keep the relation inside 1 domain or colo. Reversible: dropping the constraint and the column undoes it. Sources: [RE-S22][RE-S23]; [RD-S8].

**DM8. Change a relation's cardinality.** If a 1-to-many relation becomes many-to-many, then consider: create the link table, dual write the old foreign key and the link rows, backfill and verify, move reads then writes to the link table, then remove the old column with DM3. Or consider a link table from the start (D24), so this step is not needed. Reversible: until DM3, reads can return to the old column. Sources: [RE-S16]; [RD-S2][RD-S8].

**DM9. Remove a relation.** If you remove a relation, then consider: remove code that follows it, drop the foreign key constraint in its own migration, then drop the column or link table with DM3. Or consider keeping the constraint and only stopping writes, if old rows still need it for history. Reversible: until the column drops, re-adding the constraint with `NOT VALID` restores it. Source: [RE-S26]. The second option is an (inference).

**DM10. Promote or demote flexible attributes.** If a JSON or EAV attribute becomes stable and widely queried, then consider promoting it to a column through a generated column first (DM1, D43). If a column becomes sparse and rarely used, then consider moving it into the flexible structure with DM2 and DM3. Reversible: the generated column keeps the JSON key as the source until the promotion completes. Sources: [RD-S23][RD-S13]. Demotion is an (inference).
