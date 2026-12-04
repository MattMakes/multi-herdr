# Requirement questions

Citations such as `[RD-S3] p. 7` name a source in `sources.md` and the page where it was read. A statement marked `(inference)` is a conclusion of the guidance, not a finding of a source.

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
