# Requirement questions

Citations: `[ND-S<n>]` is a NoSQL design source, `[NE-S<n>]` a NoSQL evolution source, `[GR-S<n>]` a graph source, and `[SYN-<id>]` a finding of the research synthesis. See `sources.md`. `p<n>` is a page of the source. `(inference)` marks a statement that no source states: treat it as a proposal, not a finding.

The questions run from the most to the least effect on the model.

**Q1. "List the reads and writes your application does. For each one, how often does it run, and what does it give as input?"**
- Why: the query list decides the aggregates, the keys and the tables.
- Listen for: a full, stable list with frequencies (D8, D12). A short list of reads by 1 key (D4, D9). "We don't know yet" or "users build their own filters" (D1, D2). Many reads of the same data by different keys (D11).
- Follow-up: "Which 3 screens or API calls carry most of the traffic, and what does each one read?"

**Q2. "Does a typical request read or change 1 thing with its parts, such as 1 order with its lines, or does it combine many unrelated records?"**
- Why: NoSQL fits work that stays inside 1 aggregate.
- Listen for: 1 thing with its parts (D4, D9). Many records combined, or reports (D1, D10). Paths through relations of any depth (D3). Data that is replayed or audited as history (D6). Lookups with expiry (D7).
- Follow-up: "Take your most common request. Which records does it touch, and could they live in 1 document?"

**Q3. "Which store do you plan to use, and is that choice fixed?"**
- Why: the layout idiom differs per variant.
- Listen for: DynamoDB (D26, D27). Cassandra (D28, D29). Bigtable or HBase (D30, D31). MongoDB or Firestore (D19, D32, D33). Redis (D18). Kafka with Avro or Protobuf (D51, D52).
- Follow-up: "Is the store chosen by the team, or set by the platform you deploy on?"

**Q4. "Which changes succeed or fail together in your business rules?"**
- Why: the aggregate is the unit of atomic writes in most NoSQL stores.
- Listen for: parent and children together (D25). Independent entities together, such as 2 accounts (D5).
- Follow-up: "If the second write fails after the first succeeds, what does the user see?"

**Q5. "How much data do you hold today, how fast does it grow, and do most reads hit recent records or all records evenly?"**
- Why: size and access skew decide the key layout and the migration timing.
- Listen for: data that arrives in time order (D13, D34). Reads of ranges of related rows (D15). Small data (D38). Large data with most reads on recent records (D39). Reads spread evenly (D40).
- Follow-up: "What share of your reads touch records older than 30 days?"

**Q6. "Is there a key, user, product or counter that gets far more traffic than the others?"**
- Why: 1 hot key limits the whole table to 1 node.
- Listen for: a popular item, a global counter, a big tenant (D14). Writes in time order (D13).
- Follow-up: "What is the peak request rate for your single busiest key, against the average?"

**Q7. "For each relation, how many children can 1 parent have, and does that number keep growing?"**
- Why: bounded children embed, and unbounded children need a reference.
- Listen for: a few, bounded (D19). Growing without limit (D20). A few huge outliers (D33). Many-to-many (D24). Variable fields per subtype (D32).
- Follow-up: "What is the largest number you have seen for 1 parent, and what will it be in 2 years?"

**Q8. "What is your read to write ratio, and how often do shared values such as names or prices change?"**
- Why: the update rate decides how much to copy.
- Listen for: values that rarely change (D21). Values that freeze at write time (D22). Heavy writes (D23). Rare but expensive transactions (D12).
- Follow-up: "When a customer changes their name, how many records show that name?"

**Q9. "How many tenants or customers share the data, how large is the biggest one, and does any need isolation?"**
- Why: the tenant key decides how 1 tenant is moved, exported or deleted.
- Listen for: many small tenants (D16). Few large or regulated tenants (D16).
- Follow-up: "Have you ever had to delete or export all data of 1 customer?"

**Q10. "How long do you keep each kind of data, and does old data expire by age or by count?"**
- Why: retention decides column families, buckets and garbage collection.
- Listen for: expiry by age or count (D31). Time series kept in windows (D34). Full history kept (D6, D54).
- Follow-up: "Which data could you delete after 1 year without anyone noticing?"

**Q11. "Does any law or contract force you to delete or anonymize personal data on request?"**
- Why: deletion conflicts with immutable logs and with copied fields.
- Listen for: GDPR or similar with an event log (D56). Deletion of a field or entity everywhere (D50).
- Follow-up: "Where does a user's email address end up today, including copies?"

**Q12. "How often does the data shape change, how many teams or services read the data, and do they deploy on their own schedule?"**
- Why: high churn and independent readers need versions and compatibility rules.
- Listen for: frequent changes (D35, D47). Several teams or services (D51, D52). Long retention of messages (D53). A JSON hop between services (D57).
- Follow-up: "In the last 3 months, how many releases changed a stored field?"

**Q13. "What read latency do you promise, and are you billed per request?"**
- Why: these limits decide lazy, eager or hybrid migration.
- Listen for: a hard latency limit (D41). Per-request billing (D42). Queries over all records after a change (D44).
- Follow-up: "What is your p99 latency target for the busiest read?"

**Q14. "Is there data in the store today, and do you know every shape it holds?"**
- Why: a change on unknown data misses records.
- Listen for: existing data with unknown shapes (D59, D36). Existing data with a version field (D35, D43). Plans to make fields required (D58, D60).
- Follow-up: "Can you name a field that some old records have and new ones do not?"

**Q15. "How many engineers work on the data model, and how well do they know the store?"**
- Why: some layouts have a steep learning curve.
- Listen for: a small team new to the store (D2, D26). Custom migration code with no tests (D46).
- Follow-up: "Who on the team has run a data migration on this store before?"
