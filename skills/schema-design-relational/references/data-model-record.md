# Data model record: template

Copy this template into the project, for example as `docs/data-model.md`, or into the path the brief names. Fill every section. Write "none" in a section that has no content. Do not delete a section.

```markdown
# Data model: <application name>

Date: <YYYY-MM-DD>. Engine: <engine and version>. Mode: <person in the session | fleet worker, from the brief>.

## Application

<Line 1: what the application does, and for whom.>
<Line 2: the main entities and the main user actions.>
<Line 3: the scale today and the expected scale in 3 years.>

## Fit decision

- Chosen type: relational. Statement: <F1 ... F6>. Reason: <the answer that decided it>.
- Rejected: <document | wide-column | graph | event store>. Reason: <why it fits less well>.

## Answers

| Question | Answer | Source |
|---|---|---|
| Q1 Consistency across entities | <answer> | <person / file path / assumption> |
| Q2 History and time | <answer> | <source> |
| Q3 Tenants | <answer> | <source> |
| Q4 Data volume and growth | <answer> | <source> |
| Q5 Read and write ratio, and query shapes | <answer> | <source> |
| Q6 Who creates identifiers | <answer> | <source> |
| Q7 Engine and platform | <answer> | <source> |
| Q8 Change rate and deploy style | <answer> | <source> |
| Q9 Flexible and custom attributes | <answer> | <source> |
| Q10 Teams and applications that share the database | <answer> | <source> |
| Q11 Retention and regulation | <answer> | <source> |
| Q12 Relations that may change | <answer> | <source> |

## Decisions

| Id | Chosen option | Reason | Rejected options, with the reason |
|---|---|---|---|
| <D7> | <A. Sequence or identity> | <1 database creates every id> | <B. UUIDv7: no distributed writer is planned. C. UUIDv4: poor index locality.> |

## Model for today

<The schema: entities, keys, relations, indexes and constraints, as DDL or as a table list. Name the statement id that each choice comes from.>

## Change plan

| Likely change | Steps to add it | Steps to remove it | Downtime or full rewrite? |
|---|---|---|---|
| <change 1> | <numbered steps, with the DM id> | <numbered steps, with the DM id> | <no / yes, and the model change that removed it> |
| <change 2> | <steps> | <steps> | <answer> |
| <change 3> | <steps> | <steps> | <answer> |

## Assumptions and open choices

- Assumption: <question id>: <the assumed answer>, because <reason>. Confirm with: <person or role>.
- Open choice: <OC id>: <side chosen, or "not chosen">, because <condition>.

## Warning signs to watch

| Id | Sign | Statements to read again |
|---|---|---|
| <W2> | <sign in the running system> | <D7, D9> |
```
