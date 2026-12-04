# Warning signs

Citations: `[ND-S<n>]` is a NoSQL design source, `[NE-S<n>]` a NoSQL evolution source, `[GR-S<n>]` a graph source, and `[SYN-<id>]` a finding of the research synthesis. See `sources.md`. `p<n>` is a page of the source. `(inference)` marks a statement that no source states: treat it as a proposal, not a finding.

| Signal in the running system | Read again |
|---|---|
| 1 node, tablet or partition takes most writes, or requests are throttled while others idle | D13, D14, D16, D17, D74 |
| Latency rises for other tables on the same instance during a write burst | D13, D14 |
| Documents or arrays keep growing, or reads of 1 document slow down | D20, D33, D72 |
| 1 update of a source record fans out to many copies, or write cost rises faster than traffic | D21, D23 |
| Each new feature needs a back-fill scan of a whole table | D8, D26, D71 |
| Read latency jumps after a release and falls over the following days | D39, D41 |
| The count of records at old versions stops falling | D43 |
| The code holds handlers or load rules for many old versions | D35, D43, D48 |
| Cassandra reads slow down as deletes pile up | D29, D31 |
| A query returns only part of the data after a change | D44 |
| Loading an aggregate from the event log slows down as releases add upcasters | D54 |
| A consumer breaks after a producer deploy, or old retained data no longer decodes | D51, D52, D53, D57 |
| A validator rejects updates to old documents | D58, D60 |
| The analytics team unwinds the single table before each report | D1, D26 |
| Over 20% of commits touch the stored schema | D35, D47 |
| A removal is planned and nobody can say which records still hold the field | D50, D59 |
| A deletion request for personal data meets copies or immutable events | D21, D56 |

Sources for the signals: [ND-S27][ND-S28][ND-S23][ND-S26][ND-S18]; [NE-S3][NE-S12][NE-S18][NE-S10] p9.
