---
name: schema-design-graph
description: Use when an application needs a new data model or schema for a graph database (a labeled property graph or an RDF store), a first node type, edge type, table or collection, a redesign of a graph model, or a review of one, and when someone says "grill me on the data model". Interviews the engineer about the requirements, then guides a model that fits today's scale and is easy to extend and to contract later.
---

# Schema design: graph databases

## Purpose

Software design has no rules here. This skill gives options, each with its benefit and its cost.
The engineer decides. The skill asks the questions, shows the trade-offs, recommends 1 option with a reason, and records the choice.
The result is a model for today plus a tested plan to add and remove parts later.

## When to use, and when not

Use it for:
- A new graph data model: labeled property graph (LPG) or RDF.
- A first node type, edge type, class, table or collection in a graph project.
- A redesign or a review of a graph model.
- "Grill me on the data model."

Do not use it for:
- A single change to a live schema with a known shape. That is a data migration.
- Data that the fit check sends to another database type (step 1).

## Two modes

- **A person is in the session.** Ask the person. Ask 1 question at a time. Wait for the answer before the next question.
- **A fleet worker with no person.** Answer each question from the brief, the spec and the code first. Send the questions that stay open to the orchestrator in 1 message, each with your recommended answer (in a horch fleet: `horch tell orchestrator "<questions>"`). Do not wait for the reply. Record each question with no answer as an assumption, and continue. When a reply differs from an assumption, repeat steps 4 to 7 for the statements that the question names, and update the record.

## Step 1: fit check

Read `references/fit.md`. Use what the request already says about the main queries.
If another database type fits better, say so and stop. Name the type and the fit check (`F<n>`) that points to it.
The sibling skills are `schema-design-relational` and `schema-design-nosql`, when they are available. When the sibling skill is not available, still stop: give the database type and the `F<n>` statement as the result, and do not design that model with this skill.
If a graph fits, record LPG or RDF, and the reason. F8 covers a choice that is still open.

## Step 2: read what exists

Read the brief, the spec, the code and the current schema, if any: constraints, graph types, shapes, ontology files, import jobs and the main queries.
Note each question of `references/questions.md` that they already answer, and the file that answers it.
Do not ask a person a question that the files answer. Confirm the answer instead.

## Step 3: interview

Ask the questions of `references/questions.md` in order, Q1 first.
- Give your recommended answer with each question when the code or the brief suggests one.
- Use the follow-up of the question for a vague answer.
- Do not accept "it depends" without the condition. Ask "On what does it depend, and which case is true today?"
- Skip a question that the fit decision makes irrelevant, for example Q12 for an LPG. Record the skip.
- Stop when no open question can change the model.

`references/themes.md` explains the 10 themes (TH1 to TH10) behind the questions. Read it when an answer needs context.

## Step 4: decide

Each answer names fit checks and decision statements in the "Listen for" lines of `references/questions.md`.
For each named statement, read it in `references/decisions.md`. Then:
1. Show its options with the benefit and the cost of each, as the statement gives them.
2. Say which option the sources favor, if the statement says so.
3. Recommend 1 option for this application, and give the reason from the answers.
4. Record the chosen option and each rejected option with its reason.

Keep the statement form "If ..., then consider ... Or consider ...". A statement is an option set, not a rule.
Keep each `(inference)` mark when you quote a statement. It marks a claim that no source states.
Where the sources disagree, read `references/open-choices.md` and give both sides with their conditions.
`references/worked-example.md` shows the whole path from answers to a model.

## Step 5: draft the model

Write the model for today:
- Entities: node labels, parent labels and subtypes (or RDF classes).
- Keys: the key of each referenced entity, with its mode, or the IRI scheme.
- Relations: relationship types with their endpoints, intermediate nodes, and data on relations.
- Indexes and constraints: key constraints, participation constraints, shapes.
- Strictness of each part, and the tenant selector.

Check the draft against the "Design for today" statements (`DT<n>`) in `references/today-and-tomorrow.md`.
Test the draft against the main queries of Q1: write each query against the model.

## Step 6: test the model against change

Ask for the 3 most likely future changes, or derive them from Q5, Q8 and Q11 in fleet mode.
For each change, write:
- the steps to add it,
- the steps to remove it again.

Use the "Design for tomorrow" statements (`DF<n>`) in `references/today-and-tomorrow.md` for the steps.
If a step needs downtime or a rewrite of all data, change the model and test again. Record the change and the reason.

## Step 7: write the record

Write the record from `references/data-model-record.md` into the project. Fill every section.
Each answer names its source: the person, a file, or an assumption.
List the citation ids that the record uses. `references/sources.md` holds 1 line per source.
Check the record: it has the 8 `##` sections of the template, `grep -nE '<[a-z][a-z /-]*>' <record>` finds no template placeholder left, and `grep -n '<id>' references/*.md` finds each statement, question and source id that the record cites.
In fleet mode, report the path of the record and the open questions to the orchestrator.

## Later

When a running system no longer fits its model, read `references/warning-signs.md`.
Each signal names the statements to read again. Repeat steps 4 to 7 for those statements, and update the record.
