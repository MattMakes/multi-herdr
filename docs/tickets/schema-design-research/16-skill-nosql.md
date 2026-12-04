# 16: Write the skill schema-design-nosql

<!-- horch-ticket: 1 -->
**Persona:** primary `opus`, fallback `staff-engineer` · **Parallel:** yes
**Kind:** docs
**Review:** none
**Check:** `test "$(wc -c < skills/schema-design-nosql/SKILL.md)" -le 12288 && test "$(du -sk skills/schema-design-nosql | cut -f1)" -le 160 && test -z "$(find skills/schema-design-nosql -type f ! -name '*.md' ! -name '*.txt')"`
**Own:** `skills/schema-design-nosql/`
**Do not touch:** `skills/copied.json`, `skills/README.md`, `crates/`, `teammates/`, `docs/research/`

## Goal

Write a new own-text skill in `skills/schema-design-nosql/`.
The skill interviews an engineer about the requirements of an application.
Then it guides the design of a data model for NoSQL databases (document, key-value and wide-column stores).
The model works at today's scale and is easy to extend and to contract later.

## Source

The content comes from `docs/research/schema-design/guidance/nosql.md`. Read it in full first.
The source citations of that file point to the reports in `docs/research/schema-design/`. Read their Bibliography tables.
Read `skills/README.md` and `skills/data-migrations/SKILL.md` for the style and the limits of a skill in this repo.

## Limits of a skill in this repo

- `SKILL.md` is at most 12288 bytes.
- The whole folder is at most 160 KB.
- The folder holds only `.md` and `.txt` files.
- The skill is self-contained. It does not need another skill, a script, a download, a named model or a named tool.
- It has no machine paths and no `${CLAUDE_*}` variables.
- It does not tell its user to start a subagent.
- It does not link to `docs/research/`. A bundled skill ships without that folder.

## Files to write

1. `SKILL.md` with this frontmatter: `name: schema-design-nosql`, and a `description` that starts with "Use when".
   The description names the triggers: a new data model or schema for NoSQL databases (document, key-value and wide-column stores), a first table or collection, a redesign, a review of a model, and the words "grill me on the data model".
2. `references/fit.md`: section 2 of the guidance (when this type fits, and when it does not).
3. `references/themes.md`: section 3.
4. `references/questions.md`: section 4, the interview questions in order.
5. `references/decisions.md`: section 5, each decision statement with its id. Split it into `decisions-1.md` and `decisions-2.md` by theme if 1 file is over 60 KB.
6. `references/today-and-tomorrow.md`: sections 6 and 7.
7. `references/warning-signs.md`: section 8.
8. `references/worked-example.md`: section 9.
9. `references/open-choices.md`: section 10.
10. `references/sources.md`: 1 line per cited source: its id, authors, title, venue, year and URL.
    The guidance cites 2 reports whose ids can collide. Prefix the ids so each is unique, and use the same prefix in the citations.
11. `references/data-model-record.md`: the template of the output file (see "Output of the skill").

Keep the decision statement ids (`D1`, `D2` ...) and the question ids of the guidance. Keep each `(inference)` mark.
Keep the "If ..., then consider ... Or consider ..." form. Do not turn a statement into a rule.
Do not use "always", "never" or "must" about a design choice.

## What SKILL.md says

Write these parts, in this order. Each part points to its reference file. `SKILL.md` does not repeat the reference content.

1. **Purpose**, in 3 lines. Software has no rules: the skill gives options with benefits and costs, and the engineer decides.
2. **When to use, and when not.**
3. **Two modes.**
   - A person is in the session: ask the person. Ask 1 question at a time. Wait for the answer.
   - A fleet worker with no person: answer each question from the brief, the spec and the code first. Send the open questions to the orchestrator in 1 message. Record each question with no answer as an assumption, and continue.
4. **Step 1, fit check.** Use `references/fit.md`. If another database type fits better, say so and stop. Name the type. The sibling skills are `schema-design-relational` and `schema-design-graph`, when they are available.
5. **Step 2, read what exists.** Read the brief, the spec, the code and the current schema. Note each question that they already answer.
6. **Step 3, interview.** Ask the questions of `references/questions.md` in order. Give your recommended answer with each question when the code or the brief suggests one. Use the follow-up for a vague answer. Do not accept "it depends" without the condition. Stop when no open question can change the model.
7. **Step 4, decide.** For each answer, read the decision statements it triggers. Show the options with the benefit and the cost of each. Recommend 1 option and give the reason. Record each rejected option with its reason.
8. **Step 5, draft the model.** Write the model for today: entities, keys, relations, indexes and constraints. Use `references/today-and-tomorrow.md`.
9. **Step 6, test the model against change.** Ask for the 3 most likely future changes. For each change, write the steps to add it and the steps to remove it. Change the model when a step needs downtime or a rewrite of all data.
10. **Step 7, write the record.** Write the file from `references/data-model-record.md`.
11. **Later.** Read `references/warning-signs.md` when a running system no longer fits its model.

## Output of the skill

`references/data-model-record.md` is a template with these sections:
- Application, in 3 lines.
- Fit decision: the database type, and the types that were rejected with the reason.
- Answers: 1 row per question, with the answer and its source (person, file, or assumption).
- Decisions: 1 row per triggered decision statement: id, chosen option, reason, rejected options.
- Model for today: the schema.
- Change plan: the 3 likely changes, with the steps to add and to remove each.
- Assumptions and open choices.
- Warning signs to watch.

## Steps

1. Read the sources.
2. Write the reference files.
3. Write `SKILL.md`.
4. Run the Check command of this ticket. Shorten `SKILL.md` or split a reference file until it passes.
5. Check that each `references/` path that `SKILL.md` names exists.
6. Check that each source id in the reference files exists in `references/sources.md`.
7. Commit.

## Out of scope

- Do not edit `skills/copied.json`, `skills/README.md`, any file under `crates/` or any teammate file. Task 18 does that.
- Do not edit the guidance or the reports.
- The repo gate fails until task 18 registers the skill. That is expected. Do not fix it.

## Done when

- The Check command passes.
- `SKILL.md` has the 11 parts above, and each named reference file exists.
- No file in the folder links to `docs/research/`.
