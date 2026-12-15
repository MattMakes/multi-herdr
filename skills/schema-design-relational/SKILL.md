---
name: schema-design-relational
description: Use when an engineer needs a new data model or schema for a relational database (PostgreSQL, MySQL and similar), a first table, a redesign of a model, or a review of a model, or says "grill me on the data model". Interviews for the requirements, checks that relational fits, then guides each decision with options, benefits and costs, drafts a model that works at today's scale, and tests it against the 3 most likely changes so it stays easy to extend and to contract.
---

# Schema design: relational

## 1. Purpose

Software design has no rules here, only trade-offs. This skill gives options, each with its benefit and its cost.
The engineer decides. The skill recommends 1 option with a reason, and records what was rejected and why.
The result is a model that works at today's scale, and that is easy to extend and to contract later.

## 2. When to use, and when not

Use it for:

- A new data model or schema for a relational database.
- The first table of a new application or feature.
- A redesign of a model that no longer fits.
- A review of a model before it ships.
- A request such as "grill me on the data model".

Do not use it for:

- The steps of 1 schema change on a live system. That is migration work, not model design.
- Query tuning when the model itself is not in question.
- A model for a document, wide-column, key-value or graph database. Step 1 sends that case to its own skill.

## 3. Two modes

- **A person is in the session.** Ask the person. Ask 1 question at a time, and wait for the answer before the next one.
- **A fleet worker with no person.** Answer each question from the brief, the spec and the code first. Send every open question to the orchestrator in 1 message, each with your recommended answer (in a horch fleet: `horch tell orchestrator "<questions>"`). Do not wait for the reply. Record each question that has no answer as an assumption, with the reason for the assumed answer, and continue. When a reply differs from an assumption, repeat steps 4 to 7 for the statements that the question triggers, and update the record.

## 4. Step 1: fit check

Read `references/fit.md`. Compare the application with statements F1 to F6.
If another database type fits better, say so, name the type and the statement, and stop.
The sibling skills are `schema-design-nosql` and `schema-design-graph`, when they are available. When the sibling skill is not available, still stop: give the database type and the statement as the result, and do not design that model with this skill.
If the fit is unclear before the interview, ask Q1 and Q5 of `references/questions.md` first, then decide.

## 5. Step 2: read what exists

Read the brief, the spec, the code and the current schema (migrations, models, DDL dumps).
For each question in `references/questions.md`, note whether these files already answer it, and where.
Do not ask a question that the files answer. Show the answer and its source instead, and ask the person to confirm it.

## 6. Step 3: interview

Ask the questions of `references/questions.md` in order, Q1 to Q12. The first questions change the model most.

- Give your recommended answer with each question when the code or the brief suggests one.
- Use the follow-up of the question when an answer is vague.
- Do not accept "it depends" without the condition. Ask: "It depends on what? What happens in each case?"
- Skip a question when an earlier answer makes it irrelevant, and record why.
- Stop when no open question can change the model.

`references/themes.md` explains the 10 themes (TH1 to TH10) behind the questions. Use it to explain why a question matters.

## 7. Step 4: decide

For each answer, read the decision statements it triggers in `references/decisions.md`.

- Show each option of the statement with its benefit and its cost.
- Recommend 1 option, and give the reason from the answers.
- Record each rejected option with its reason.
- Keep the "If ..., then consider ... Or consider ..." form. A statement is an option set, not a rule.
- Say when a statement or an option is marked `(inference)`: no source measured it.
- Where the sources disagree, read `references/open-choices.md`. Present both sides with the condition that favors each. Let the engineer pick.

## 8. Step 5: draft the model

Write the model for today: entities, keys, relations, indexes and constraints.
Use the "Design for today" statements (DT1 to DT8) in `references/today-and-tomorrow.md`.
Name the statement id behind each choice.
Declare each rule the application relies on in the first version, while the tables are empty.
Load the DDL into an empty database of the target engine and version, with the local server or container that the repository already uses. Check: the DDL runs with no error, and each constraint that the model relies on rejects 1 bad row. When no such database is available, write in the record that the DDL did not run, and why.
`references/worked-example.md` shows a complete pass, from interview answers to DDL.

## 9. Step 6: test the model against change

Ask for the 3 most likely future changes: a new field, a new entity, a relation that changes cardinality, a new tenant shape, a removed feature.
For each change, write the steps to add it and the steps to remove it. Use the "Design for tomorrow" statements (DM1 to DM10) in `references/today-and-tomorrow.md`.
If a step needs downtime or a rewrite of all data, change the model now and record the change. Then test again.

## 10. Step 7: write the record

Write the record file from the template in `references/data-model-record.md`. Put it at the path the brief names. With no path in the brief, put it where the repository keeps design documents, and else at `docs/data-model.md`. Fill every section.
Each answer names its source: the person, a file, or an assumption.
Each decision row names the statement id, the chosen option, the reason and the rejected options.
Cite sources by the ids in `references/sources.md`.
Check the record: it has the 8 `##` sections of the template, and `grep -nE '<[a-z][a-z /-]*>' <record>` finds no template placeholder left. Then report the path of the record, and in fleet mode the open questions, to the person or the orchestrator.

## 11. Later

When a running system no longer fits its model, read `references/warning-signs.md`.
Each sign (W1 to W18) names the statements to read again. Put the signs that apply in the record.
