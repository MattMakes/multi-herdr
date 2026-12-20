---
name: schema-design-nosql
description: Use when an engineer needs a new data model or schema for a NoSQL database (a document, key-value or wide-column store, or an event log of serialized records), a first table or collection, a redesign of a model, or a review of a model, or says "grill me on the data model". Interviews the engineer about the requirements of the application, then gives the options for each design choice with their benefit and cost, and writes a data model record that fits today's scale and is easy to extend and to contract later.
---

# Schema design: NoSQL

## Purpose

Software design has no rules here. Each choice has options, and each option has a benefit and a cost.
This skill finds the requirements, shows the options that they trigger, and recommends 1 with its reason.
The engineer decides. The skill records the decision.

## When to use, and when not

Use it for:
- a new data model for a document store, a key-value store, a wide-column store or an event log;
- a first table, collection or key pattern;
- a redesign of a model that no longer fits;
- a review of a model before or after a release;
- "grill me on the data model".

Do not use it for:
- the steps of 1 migration on a model that is already decided (use the repository's migration practice);
- a relational or graph model (see Step 1);
- a choice of store vendor on price or operations alone.

## Two modes

- **A person is in the session.** Ask the person. Ask 1 question at a time. Wait for the answer before the next question.
- **A fleet worker with no person.** Answer each question from the brief, the spec and the code first. Send all open questions to the orchestrator in 1 message, each with your recommended answer (in a horch fleet: `horch tell orchestrator "<questions>"`). Do not wait for the reply. Record each question with no answer as an assumption, and continue. When a reply differs from an assumption, repeat Steps 4 to 7 for the statements that the question names, and update the record.

## Step 1: fit check

Read `references/fit.md` (statements D1 to D7). Ask Q1 and Q2 of `references/questions.md` first if the brief does not answer them.
If another database type fits better, say so and stop. Name the type and the statement that sends the engineer there.
The sibling skills are `schema-design-relational` and `schema-design-graph`, when they are available. When the sibling skill is not available, still stop: give the database type and the statement as the result, and do not design that model with this skill.
If NoSQL fits (D4), continue.

## Step 2: read what exists

Read the brief, the spec, the code and the current schema (validators, mappers, key patterns, table definitions, serialized schemas).
For each question in `references/questions.md`, note whether these files already answer it, and where.

## Step 3: interview

Ask the questions of `references/questions.md` in order, from Q1 to Q15. Skip a question that Step 2 answered, and show that answer for confirmation.
- Give your recommended answer with each question when the code or the brief suggests one.
- Use the follow-up of the question for a vague answer.
- Do not accept "it depends" without the condition. Ask: "It depends on what?"
- Each answer names the decision statements to read in Step 4.
- Stop when no open question can change the model.

`references/themes.md` explains the 9 themes (TH1 to TH9) behind the statements. Read it when the engineer asks why a question matters.

## Step 4: decide

For each answer, read the decision statements that it triggers in `references/decisions.md` (D8 to D60).
- Show the options of each statement, with the benefit and the cost of each.
- Recommend 1 option and give the reason, with the answer that supports it.
- A `Prefer` line states the condition under which a source names a winner. Use it only when that condition holds.
- Mark an option that rests on an `(inference)` as a proposal.
- Record each rejected option with its reason.
- When 2 sources disagree, read `references/open-choices.md` (OC1 to OC10). Show both sides and the condition that decides.

## Step 5: draft the model

Write the model for today: entities and aggregates, keys, relations (embedded, referenced or copied), indexes and constraints, and the version field.
Use `references/today-and-tomorrow.md`, part "Design for today" (D61 to D66), to check correctness, performance and scale at the current size.
List each access pattern with its share of traffic, and the table, index or key that serves it.
`references/worked-example.md` shows a complete interview and its model.

## Step 6: test the model against change

Ask for the 3 most likely future changes. Suggest candidates from the answers to Q1, Q7 and Q12 when the engineer has none.
For each change, write the steps to add it and the steps to remove it. Use part "Design for tomorrow" of `references/today-and-tomorrow.md` (D67 to D75).
If a step needs downtime or a rewrite of all data, change the model now. Record the change and the reason.

## Step 7: write the record

Write the data model record from `references/data-model-record.md`. Put it where the repository keeps design documents, or where the brief says.
Cite the statement ids (`D<n>`), question ids (`Q<n>`) and open choice ids (`OC<n>`) in the record.
`references/sources.md` lists each source that the reference files cite.
Check the record: it has the 8 `##` sections of the template, `grep -nE '<[a-z][a-z /-]*>' <record>` finds no template placeholder left, and `grep -n '<id>' references/*.md` finds each `D<n>`, `Q<n>` and `OC<n>` id that the record cites.

## Later

When a running system no longer fits its model, read `references/warning-signs.md`. Each signal names the statements to read again. Then return to Step 4 for those statements.
