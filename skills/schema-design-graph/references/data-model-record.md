# Data model record: <application name>

Copy this template into the project, for example as `docs/data-model.md`. Fill each section. Keep the ids of the questions (`Q<n>`), the fit checks (`F<n>`) and the decision statements (`D<n>`, `DT<n>`, `DF<n>`).

## Application

<Line 1: what the application does.>
<Line 2: who uses it, and the main questions it answers.>
<Line 3: the scale today and the expected scale in 2 years.>

## Fit decision

- Database type: <labeled property graph | RDF store>, from <F5, F6, F7, F8>.
- Rejected types:

| Type | Fit check | Reason |
|---|---|---|
| <document store> | <F1> | <reason> |

## Answers

| Question | Answer | Source |
|---|---|---|
| Q1 | <answer> | <person: name or role / file: path / assumption> |

## Decisions

| Id | Chosen option | Reason | Rejected options, with the reason |
|---|---|---|---|
| D<n> | <A: short name> | <reason> | <B: reason. C: reason.> |

## Model for today

Node labels and parent labels, relationship types with their endpoints, keys with their mode (EXCLUSIVE, MANDATORY, SINGLETON, IDENTIFIER), indexes, constraints, the strictness of each part, and the tenant selector. For RDF: classes, properties, IRI scheme, named graphs and shapes.

```
<schema sketch>
```

## Change plan

| Likely change | Steps to add it | Steps to remove it | Downtime or full rewrite? |
|---|---|---|---|
| 1. <change> | <1. ... 2. ...> | <1. ... 2. ...> | <no> |
| 2. <change> | | | |
| 3. <change> | | | |

## Assumptions and open choices

- Assumption: <a question with no answer, and the answer the model assumes>. Affects: <D<n>>.
- Open choice: <O<n> or a decision the team has not made>, and the condition that settles it.

## Warning signs to watch

| Signal | Read again |
|---|---|
| <signal from warning-signs.md that applies to this model> | <D<n>> |
