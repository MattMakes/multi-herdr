# Warning signs

Citations such as `[RD-S3] p. 7` name a source in `sources.md` and the page where it was read. A statement marked `(inference)` is a conclusion of the guidance, not a finding of a source.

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
