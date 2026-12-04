# 13: Write the design guidance for NoSQL databases

<!-- horch-ticket: 1 -->
**Persona:** primary `opus`, fallback `researcher` · **Parallel:** yes
**Kind:** report
**Review:** none
**Check:** none
**Own:** `docs/research/schema-design/guidance/nosql.md`
**Do not touch:** `docs/research/schema-design/README.md`

## Goal

Write `docs/research/schema-design/guidance/nosql.md`.
It turns the research on NoSQL databases into themes and if-then decision statements for future projects.

A later task builds a skill from this file.
That skill interviews an engineer about the requirements of an application.
Then it helps the engineer design a data model that works at today's scale and is easy to extend later.
So the file must give the skill 3 things: the questions to ask, the meaning of each answer, and the options that follow.

## Inputs

Read these files in full first:
- `docs/research/schema-design/nosql-design nosql-evolution.md` (report)
- `docs/research/schema-design/pdfs/nosql-design nosql-evolution.md` (list of the downloaded PDFs)
- `docs/research/schema-design/README.md` (the synthesis of all 3 database types)

Then read the source PDFs. They are outside the repo, in:
- `/Users/matthewscott/repo/multi-herdr/ai_docs/research/schema-design/pdfs/nosql-design nosql-evolution/`

Read each PDF that supports a technique you use. Use the Read tool with the `pages` parameter.
The reports are summaries. The PDFs have the detail: conditions, numbers, limits and counter-examples. Take that detail into the guidance.

## Rules for the content

- Software has no rules. Do not write "always", "never" or "must" about a design choice.
- Write each decision statement in this form:
  "If <a fact about the application>, then consider <option A>. Or consider <option B>. Or consider <option C>."
- Give each option 1 line for its benefit and 1 line for its cost.
- Say what makes 1 option better than the others, when the sources say it.
- Give 2 or more options when the sources support them. A statement with 1 option says why no alternative applies.
- The "if" part is a fact that an engineer can find in an interview: data volume, read and write ratio, query shapes, change rate, team size, consistency need, tenant count, retention, regulation.
- Cite each statement as `<report file> [S<n>]`. Add the page or section of the PDF when you read it there.
- Mark a statement that is your own inference with `(inference)`. Do not present an inference as a finding.
- Cover these variants where the guidance differs: document stores (MongoDB, Firestore); key-value stores (DynamoDB); wide-column stores (Cassandra, Bigtable); event logs with serialized records (Avro, Protocol Buffers).
- Prefer practical benefit over theory. For each theme, say what goes wrong in production without it.

## Layout of the file

1. `## How to use this file`: 10 lines or fewer.
2. `## When this database type fits, and when it does not`: if-then statements that send the engineer to another type. The skill uses them to stop early.
3. `## Themes`: 6 to 10 themes. A theme is 1 idiomatic idea of how to design and build with this database type. Each theme has: a name, the idea in 3 lines or fewer, the practical benefit, and what goes wrong without it.
4. `## Requirement questions`: the interview. Order the questions from the most to the least effect on the model. Each question has:
   - the question, in the words the skill says to the engineer;
   - why it matters, in 1 line;
   - the answers to listen for, and the id of each decision statement that an answer triggers;
   - 1 follow-up question for a vague answer.
5. `## Decision statements`: grouped by theme, with ids `D1`, `D2` and so on. At least 40 statements.
6. `## Design for today`: statements about correctness, performance and scale at the current size.
7. `## Design for tomorrow`: statements about how to add, change and remove fields, entities and relations. Include how to keep each choice reversible.
8. `## Warning signs`: signals in a running system that a past choice no longer fits, each with the decision statements to read again.
9. `## Worked example`: 1 small application. Show 6 interview answers, the decision statements they trigger, and the data model that results.
10. `## Open choices`: points where the sources disagree. State both sides and the condition that favors each side.

## Steps

1. Read the inputs.
2. List the techniques and their conditions. Group them into themes.
3. Write the decision statements. Then write the requirement questions from the "if" parts.
4. Check that each decision statement id that a question names exists.
5. Check that each decision statement has a citation or `(inference)`.
6. Commit the file.

## Out of scope

- Do not write the skill. Do not create a `SKILL.md` file.
- Do not edit the reports or the PDF lists.
- Do not add new web research, except to settle 1 point that the PDFs leave open. Cite the new source in full.
- Do not copy a PDF into the repo. Do not quote more than 2 sentences from 1 source.

## Done when

- `docs/research/schema-design/guidance/nosql.md` has the 10 sections of the layout.
- It has at least 40 decision statements, and each has a citation or `(inference)`.
- Each requirement question names at least 1 decision statement id that exists.
- No decision statement uses "always", "never" or "must" about a design choice.
