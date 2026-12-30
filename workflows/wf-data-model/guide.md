# Design or change a data model

This guide is for the operator who wants a new data model, or a new shape for data that is already stored. After the run you have an approved model and a migration that was rehearsed on a copy. No worker changes your live data: you run the migration yourself, from the runbook.

For the phases, teammates and outputs, run `horch workflow show wf-data-model`.

## When to use it

- You need the first schema of an application or of a large feature.
- You must split, merge, move or retype stored data without losing a row.
- The present model no longer fits, and you want another one compared and criticised before you build it.

Use another workflow in these cases:

- The schema change is a small part of a feature: `wf-new-feature`.
- The model is right and the queries are slow: `wf-performance-fix`.
- There is no service yet, and you need its endpoints too: `wf-backend-service`.
- The domain and its boundaries are not clear yet: `wf-ddd-design`.

One run makes 1 model for 1 kind of database. For 2 stores, run it 2 times.

## What you get

All reports are in `docs/data/`:

- The access patterns, sizes and growth, with the source of each number.
- A data model record for the kind of database that you chose, with the rejected options.
- A critique of that model by a teammate who did not write it.
- The migration with its tests, the changed code that reads and writes the data, and the runbook `06-migration.md`.
- The rehearsal report `07-rehearsal.md`, with the output of each step up and back.

With live data, the run also writes `docs/release-check.md`. It gives the migration order, the rollback steps and the open risks.

When the repository has a remote, you also get a pull request.

## Before you start

- **Toolchain:** `sqlite3` and `python3`. Your own database engine and its client are not in the toolchain check, so make sure that the engine runs on this host. The model phase loads the schema into an empty database, and the rehearsal needs a real one.
- **Repository:** the run lands its work on a git branch. In an empty folder, run `git init` and make 1 commit first.
- **Check command:** horch finds the check of a Rust, Godot or Swift repository. For another repository, pass the test command with `--check`. When the repository has no tests yet, pass `--check 'sh scripts/check.sh'`, and the migration phase writes that file.
- **Access:** give a copy of the live data, or a schema dump with the row counts, and write its path in your request. The rehearsal makes its own copy from yours and does not change or delete yours. A production password is not necessary. With no copy, the rehearsal uses made rows of the same size, and it cannot find a bad row that nobody told it about.
- **Personal data:** remove it from the copy when you can. Keep the copy outside the repository. The reports and the tests contain counts, commands and made rows, not rows of people. When the repository has a remote, horch pushes the reports each time a phase lands, and not only at the end.
- **Cost:** the estimate is 10 agent sessions and 38 USD at list price. A second critique adds about 7 USD. A second rehearsal adds about 13 USD, because the fix of the migration gets a full code review. The estimate comes from the price of earlier sessions, not from a run of this workflow.

Write your request with 3 facts: the change that you want, the database engine with its version, and the place of the copy. Then look at the plan. This command writes nothing:

```
horch workflow plan wf-data-model --answer model_kind=relational --answer live_data=yes --check '<your test command>' --dry-run
```

This command writes `MAP.md` and the tickets, and starts nothing:

```
horch workflow plan wf-data-model --request '<your request>' --answer model_kind=relational --answer live_data=yes --check '<your test command>' --out ai_docs/plans/my-model/
```

Replace `my-model` with a short name for the run. For a long request, write it to a file and pass `--request @<file>`. Then tell the orchestrator to queue `ai_docs/plans/my-model/MAP.md`. You can also give the orchestrator your request and the id of this workflow, and it does these steps for you.

## The phases

The access patterns come first, because a model is only right or wrong for the reads and writes that it serves. Then 1 model phase runs, for the kind of database that you chose. The other 2 are off.

The critique comes before the migration on purpose. A wrong key costs 1 edit in a document now, and a second migration later.

With live data, the migration adds the new shape beside the old one, copies the rows, switches the code, and removes the old shape last. Old and new code therefore work side by side until the last step, and each step has a way back. The last step is a separate migration. No deploy runs it by itself, so you choose when the old shape goes.

The rehearsal is the final review. A new session runs the runbook on a copy, stops the backfill in the middle, starts it again, and then goes back to the old schema. It also writes rows between the steps, because a way back that keeps only the old rows loses the work of your users.

## Questions and gates

The run asks 2 questions before it starts:

- `model_kind`: the kind of database. When you are not sure, keep `relational`. The model phase first checks that this kind fits.
- `live_data`: answer `yes` when stored rows must stay correct. Answer `no` for a new store or for data that you can delete, and say in your request which data that is. With `no`, the migration makes the new schema in an empty store and has its removal. There is no backfill and no release check, and the stored rows are lost when you run it.

There is 1 gate, before the migration: you approve the model after the critique. The question names only `docs/data/05-critique.md`. Read the model record too: `02-relational.md`, `03-nosql.md` or `04-graph.md` in the same folder. Look at these parts:

- the last line of the critique;
- each decision that rests on an assumption;
- the section "Open points", when the model record has one. It names a better kind of database with its reasons;
- with live data, the rule that makes each new value from the old one, and the rule for the way back;
- the 3 later changes.

This gate has no default answer, so the run waits for you.

## When it goes wrong

- **`plan` refuses because it finds no stack check:** pass `--check` with the test command of the repository.
- **The model phase says that another kind of database fits better:** the worker writes the model of the kind that you chose, and names the better kind under "Open points" of the model record. Decide the kind at the gate. A yes keeps the kind that you chose. To change it, do not say yes, and tell the orchestrator the other `model_kind`. It cancels the tasks that wait, plans again into a new folder, and queues the new map. The first phase runs again. The worker asks before the gate only when your kind cannot serve an access pattern at all.
- **An answer is wrong:** the first phase compares your 2 answers with the repository and its data, and asks before it goes on. Correct the answer in the same way.
- **The critique still asks for changes after 2 rounds:** horch asks "Continue?" and the question of the gate together, as 1 question. Read the open lines `- [ ]` first. A yes approves the model with these findings, and horch queues no more fix. To close them, do not say yes. Most often a rule of the data is not decided yet. Decide it, and tell the orchestrator to queue a fix and a new critique.
- **You do not approve the model:** say what is wrong. The orchestrator queues a correction of the model. The migration stays on hold until you say yes.
- **The approved model is wrong, and a later phase finds it:** the worker does not change the model. The migration phase asks you when the model does not work, and the rehearsal writes the fault as an open line `- [ ]`. The orchestrator queues a correction of the model. Approve it again before the migration changes.
- **Some rows do not fit the new shape:** the worker keeps the old value of the user, and names the step and its recommendation under "Open points" in `06-migration.md`. Choose to convert, to keep the row aside, or to stop.
- **The rehearsal fails:** horch queues a fix of the migration and then a new rehearsal. It stops after 3 rehearsals, or earlier when a round does not close findings, and asks you. A yes starts the docs step with the findings still open, and queues no fix. For 1 more fix, do not say yes: tell the orchestrator to queue a fix and a new rehearsal. Do not run the runbook on live data before the last line of `07-rehearsal.md` is `Verdict: accept`.
- **The live migration fails:** stop, and follow the way back of that step in the runbook. Do not write a new command during the fault.

## Next workflow

- `wf-release-readiness`: before you ship the change and run the migration on live data.
- `wf-performance-fix`: when a query is still slow on the new model.
- `wf-new-feature`: to build on the new model.
