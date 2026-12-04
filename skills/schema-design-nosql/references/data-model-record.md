# Data model record template

Copy this template into the output file. Replace each `<...>` with the content. Keep every section. Write "none" in a section with no content.
Use the decision ids (`D<n>`), question ids (`Q<n>`) and open choice ids (`OC<n>`) of the reference files.

---

```markdown
# Data model: <application name>

Date: <yyyy-mm-dd>. Store: <store and version>. Mode: <person in the session | fleet worker, no person>.

## Application

<Line 1: what the application does.>
<Line 2: who or what reads and writes the data.>
<Line 3: the scale today: data size, request rate, growth.>

## Fit decision

- Chosen type: <document | key-value | wide-column | event log>, with <store>.
- Statements that decided it: <D1 to D7 ids>.

| Rejected type | Reason |
|---|---|
| <relational | graph | other NoSQL type> | <the reason, with the statement id> |

## Answers

| Question | Answer | Source |
|---|---|---|
| Q1 | <answer> | <person | file path | assumption> |
| Q2 | <answer> | <source> |
| ... | ... | ... |

## Decisions

| Id | Chosen option | Reason | Rejected options, with reason |
|---|---|---|---|
| D<n> | <option> | <benefit that wins, and the answer that triggered it> | <option: its cost here> |

## Model for today

For each collection, table, key pattern or event stream:

- `<name>`: `<shape: fields, with the key and the sort key marked>`
  - Key: <partition key, sort or clustering key, and why (D ids)>.
  - Embedded, referenced or copied data: <what, and why (D ids)>.
  - Indexes: <each index and the access pattern it serves>.
  - Constraints and validation: <validator level, required fields, version field>.
  - Atomic writes: <what changes together, and how>.

Access patterns:

| Access pattern | Share of traffic | Served by |
|---|---|---|
| <read or write> | <%> | <table, index or key> |

## Change plan

| Likely change | Steps to add | Steps to remove | Downtime or full rewrite? |
|---|---|---|---|
| 1. <change> | <ordered steps, with D ids> | <ordered steps, with D ids> | <no, or the reason and the model change made> |
| 2. <change> | <steps> | <steps> | <answer> |
| 3. <change> | <steps> | <steps> | <answer> |

## Assumptions and open choices

| Id | Assumption or open choice | Effect if wrong | Who can answer |
|---|---|---|---|
| A1 | <assumption for a question with no answer> | <which decision changes> | <person or team> |
| OC<n> | <open choice that applies, and the side taken> | <effect> | <who> |

## Warning signs to watch

| Signal | Statements to read again | How to see it |
|---|---|---|
| <signal from warning-signs.md> | <D ids> | <metric, log or scan> |
```
