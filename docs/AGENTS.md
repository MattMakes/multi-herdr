# docs

## Purpose

The contributor handbook and the project's records: where each concern lives, the gate, the recipes, the decision records, the specs and the live-check results. The user guide is the top-level `README.md`.

## Ownership

- `README.md`, `architecture.md`, `command-flow.md`, `testing-and-gates.md`, `fleet-workflow.md`: the handbook
- `skills-and-teams.md`, `phase-skills.md`, `runtime-skill-checks.md`, `ledger-schema-change.md`: reference pages
- `recipes/`: step-by-step changes (add a harness, a skill, a teammate, a command, a workflow)
- `adr/`: 1 file per decision, with the index `adr/README.md`
- `specs/`: the specs that a check or an `AGENTS.md` still reads. `specs/mutation-tests/`: 1 file per mutation area, under the rules of `specs/mutation-tests.md`
- `live-checks/`: the tracked result of each live-check family
- `cleanroom/`: the provenance that `skill-intake` writes for each clean-room skill. `security/`: the security review that teammates cite

## Local Contracts

- `architecture.md` is checked by tests. Every `pub mod` of `crates/horch-core/src/lib.rs` and every entry of `crates/horch/src/cmd/` needs a row whose first cell is the name in backticks (`crates/horch-core/tests/architecture_doc.rs`)
- An ADR records 1 decision. Take the next free number, name the file `NNNN-the-decision-in-kebab-case.md`, write a title that states the decision, 1 or 2 paragraphs, then `## Consequences`, and add a line to `adr/README.md`
- `adr_numbers_are_unique` (`crates/horch-core/tests/architecture_doc.rs`) fails when 2 files in `adr/` have the same number. Rename the new file, also when a merge brings 2 files with 1 number
- A row `| TEL-05 | ...` in a spec table whose second header cell is `Requirement` or `Check` defines a requirement ID. Each ID needs a test whose name starts with the lowercase ID. `scripts/check-req-coverage.sh` reads every `specs/*.md`
- A ticket follows `specs/ticket-format.md`: 1 file `<NN>-<name>.md` in the tickets folder of its run, numbered from `01` in dependency order. The `trf_02_*` tests pin the format
- No file may hold the spec-todo marker that gate step 1 searches for, and no Markdown line may start with its pending placeholder. Close the marker before you commit
- A live-check result file keeps its old tables. Append the new dated table

## Work Guidance

- Use the terms of the top-level `GLOSSARY.md`, and not the words an entry lists under "Avoid"
- A recipe names every file to change and the check for each step

## Verification

- `cargo test -p horch-core --test all architecture_doc::` after a change to `architecture.md`
- `scripts/check-req-coverage.sh` after a change to a spec table
- `cargo test -p horch-core --test all trf_02_ticket_template::` after a change to the ticket format

## User Preferences

- A doc written to build a feature (a run spec, a ticket, a map, a plan, a report) is useful only while the feature is built. It lives in `ai_docs/plans/<slug>/`, which git ignores, and does not merge into the code
- When the feature lands, keep only a decision at the level of an ADR: write it as an ADR, or add it to the ADR that it changes. Delete the rest. Git keeps the history
- `docs/` has no `tickets/` folder. `docs/specs/` holds only a spec that a check reads (a requirement table, `ticket-format.md`, `mutation-tests.md`) or that an `AGENTS.md` names as the reference of its code. Do not commit a new run spec there unless the operator explicitly asks to track a permanent contract
- Review the ADRs often and keep them few. Merge the records of 1 subject into 1 record, delete a record that the code or a later record made untrue, and do not record a specific rule that will go out of date. An ADR states a decision and its reason, not the details that the code states

## Child KEYS Index

- None
