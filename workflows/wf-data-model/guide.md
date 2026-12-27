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

## What you get

All reports are in `docs/data/`:

- The access patterns, sizes and growth, with the source of each number.
- A data model record for the kind of database that you chose, with the rejected options.
- A critique of that model by a teammate who did not write it.
- The migration with its tests, the changed code that reads and writes the data, and the runbook `06-migration.md`.
- The rehearsal report `07-rehearsal.md`, with the output of each step up and back.

With live data, the run also writes `docs/release-check.md`. It gives the migration order, the rollback steps and the open risks.

## Before you start

- **Toolchain:** `sqlite3` and `python3`. Your own database engine and its client are not in the toolchain check, so make sure that the engine runs on this host. The model phase loads the schema into an empty database, and the rehearsal needs a real one.
- **Check command:** horch finds the check of a Rust, Godot or Swift repository. For another repository, pass the test command with `--check`.
- **Access:** give a copy of the live data, or a schema dump with the row counts. A production password is not necessary. With no copy, the rehearsal uses made rows of the same size, and it cannot find a bad row that nobody told it about.
- **Personal data:** remove it from the copy when you can. Keep the copy outside the repository. The reports contain counts and commands, not rows of people.
- **Cost:** the estimate is 10 agent sessions and 38 USD at list price. Each extra fix round adds about 7 USD.

Look at the plan first. This command writes nothing:

```
horch workflow plan wf-data-model --answer model_kind=relational --answer live_data=yes --check "<your test command>" --dry-run
```

## The phases

The access patterns come first, because a model is only right or wrong for the reads and writes that it serves. Then 1 model phase runs, for the kind of database that you chose. The other 2 are off.

The critique comes before the migration on purpose. A wrong key costs 1 edit in a document now, and a second migration later.

The migration adds the new shape beside the old one, copies the rows, switches the code, and removes the old shape last. Old and new code therefore work side by side until the last step, and each step has a way back.

The rehearsal is the final review. Another teammate runs the runbook on a copy, stops the backfill in the middle, starts it again, and then goes back to the old schema.

## Questions and gates

The run asks 2 questions before it starts:

- `model_kind`: the kind of database. When you are not sure, keep `relational`. The model phase first checks that this kind fits.
- `live_data`: answer `yes` when stored rows must stay correct. Answer `no` for a new store or for data that you can delete. With `no`, the migration is the first schema and its removal, and there is no release check.

There is 1 gate, before the migration: you approve the model after the critique. Read the model record and `docs/data/05-critique.md` together. Look at the last line of the critique, at each decision that rests on an assumption, and at the 3 later changes. This gate has no default answer, so the run waits for you.

## When it goes wrong

- **`plan` refuses because it finds no stack check:** pass `--check` with the test command of the repository.
- **The model phase says that another kind of database fits better:** the worker writes no model and asks the orchestrator. Decide the kind. To change it, close the run and plan again with the other `model_kind`. The access report is still valid.
- **The critique still asks for changes after 2 rounds:** horch asks you if the run continues. Most often a rule of the data is not decided yet. Decide it, and tell the orchestrator the answer.
- **You do not approve the model:** say what is wrong. The migration stays on hold until a new model is ready.
- **Some rows do not fit the new shape:** the worker asks before it changes or drops the value of a user. Choose to convert, to keep the row aside, or to stop.
- **The rehearsal fails:** horch queues a fix of the migration and then a new rehearsal, at most 3 rounds. Do not run the runbook on live data before the last line of `07-rehearsal.md` is `Verdict: accept`.
- **The live migration fails:** stop, and follow the way back of that step in the runbook. Do not write a new command during the fault.

## Next workflow

- `wf-release-readiness`: before you ship the change and run the migration on live data.
- `wf-performance-fix`: when a query is still slow on the new model.
- `wf-new-feature`: to build on the new model.
