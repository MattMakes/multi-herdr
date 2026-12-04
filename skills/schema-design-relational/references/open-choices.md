# Open choices

Citations such as `[RD-S3] p. 7` name a source in `sources.md` and the page where it was read. A statement marked `(inference)` is a conclusion of the guidance, not a finding of a source.

## Open choices

Points where the sources disagree. Each side names the condition that favors it.

| Id | Question | Side A, and when it fits | Side B, and when it fits |
|---|---|---|---|
| OC1 | How far to normalize | Denormalize for performance when a read path is measured slow; full normalization is not an obligation (Kent). Dimensional models need fewer joins and are easier to understand. Fits reporting and KPI use. [RD-S3][RD-S8] p. 14 | High normalization is often faster through table elimination when queries touch few attributes, data is sparse or historized, and keys are short. Fits history-keeping models. [RD-S7] p. 19–22 |
| OC2 | Where 6NF belongs | Possibly a bad idea for current-only data. Fits OLTP without history. [RD-S5] p. 25 | Applied to all data for non-destructive evolution. Fits warehouses with constant source change. [RD-S7] p. 1, p. 29 |
| OC3 | Natural or surrogate key | A meaningful key when one exists (Chen). Fits business ids that do not change. [RD-S2] p. 8 | An artificial key for simplicity. Fits ids that can change or merge. [RD-S2] p. 8; [RD-S28]. No measured evidence on either side. |
| OC4 | UUIDv7 or UUIDv4 | UUIDv7 for index locality. Fits primary keys on large tables. [RD-S17] p. 32; [RD-S30] | UUIDv4 for any security use. Fits ids exposed to users. [RD-S17] |
| OC5 | EAV and generic structures | Right for sparse, numerous, volatile attributes with a metadata layer. [RD-S13] | An antipattern for ordinary data; JSON documents with a somewhat fixed structure. [RD-S29][RD-S18] |
| OC6 | Anchor Modeling or Data Vault | Anchor: easier, non-destructive evolution. Fits fast-changing models with a small team that accepts many tables. [RD-S9] p. 3; [RD-S7] | Data Vault: fewer objects, more tool support, proven across domains. Fits integration of many sources with existing tooling. [RD-S9] p. 3; [RD-S8] |
| OC7 | Per-tenant tables or databases | Many per-tenant tables in 1 database degrade beyond about 50,000 tables. [RD-S14] p. 2, p. 7 | Database per tenant is practical at more than 100,000 databases with fleet tools. [RD-S24]. The 2 measure different things: tables in 1 database, against databases in a managed service. |
| OC8 | Declared foreign keys | Staged, low-lock foreign keys are available. Fits a single database with several writers. [RD-S19][RD-S20] | Rarely used in practice for performance, and impossible across shards. Fits sharded or very high write rates. [RE-S7] p. 6; [RE-S23] |
| OC9 | Compatibility in the database or the application | Views and triggers keep old versions alive (pgroll, InVerDa). Fits many client versions at once. [RE-S10][RE-S19][RE-S14] | Dual writes and ORM ignore rules. Fits 1 team that owns every reader. [RE-S16][RE-S24][RE-S26] |
| OC10 | Triggers or log-based change capture | Triggers (pt-osc, LHM, pgroll, refactoring scaffolding). Fits moderate write rates. [RE-S13][RE-S18][RE-S19] | Binlog-based (gh-ost), after triggers caused outages at GitHub. Fits hot tables at large scale. [RE-S17] |
| OC11 | Length of a transition period | Quarters or years for shared databases. [RE-S13] | 1 release at GitLab, with 1 team that owns all code. [RE-S26] |
| OC12 | Native online DDL or external tools | MySQL 8.0 runs many changes instantly. Fits operations listed as INSTANT. [RE-S21] | gh-ost, because native DDL could not be throttled or interrupted. Fits long copies on hot tables. [RE-S17] |
| OC13 | Eager or lazy conversion | Eager: later reads stay fast, and the old shape is gone by a date. [RE-S2] p. 12 | Lazy: the change is fast and can be withdrawn, but needs a final sweep. Stripe used both. [RE-S2] p. 12; [RE-S16] |
| OC14 | How much schemas change | About 65 atomic changes per release. Design every table for change. [RE-S7] p. 5 | Most tables are rigid or quiet. Design for change in the 20–30% of tables that take 80% of changes. [RE-S8]; [RE-S7] p. 1 |
