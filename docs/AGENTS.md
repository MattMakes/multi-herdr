# docs

## Purpose

The contributor handbook and the project's records: where each concern lives, the gate, the recipes, the decision records, the specs, the tickets and the live-check results. The user guide is the top-level `README.md`.

## Ownership

- `README.md`, `architecture.md`, `command-flow.md`, `testing-and-gates.md`, `fleet-workflow.md`: the handbook
- `skills-and-teams.md`, `phase-skills.md`, `runtime-skill-checks.md`, `ledger-schema-change.md`: reference pages
- `recipes/`: step-by-step changes (add a harness, a skill, a teammate, a command)
- `adr/`: 1 file per decision, with the index `adr/README.md`
- `specs/`: 1 spec per feature. `specs/mutation-tests/`: 1 file per mutation area, under the rules of `specs/mutation-tests.md`. `tickets/<slug>/`: the tickets and the map of a spec
- `live-checks/`: the tracked result of each live-check family
- `cleanroom/`, `research/`, `security/`: notes and reviews
- `research/schema-design/`: the sources of the skills `schema-design-relational`, `schema-design-nosql` and `schema-design-graph`. It holds 5 cited reports, the synthesis `README.md`, `guidance/` (1 file per database type, which its skill is built from), `pdfs/` (lists of where each source PDF can be had; no PDF is committed) and `gaps.md`

## Local Contracts

- `architecture.md` is checked by tests. Every `pub mod` of `crates/horch-core/src/lib.rs` and every entry of `crates/horch/src/cmd/` needs a row whose first cell is the name in backticks (`crates/horch-core/tests/architecture_doc.rs`)
- An ADR records 1 decision. Take the next free number, name the file `NNNN-the-decision-in-kebab-case.md`, write a title that states the decision, 1 or 2 paragraphs, then `## Consequences`, and add a line to `adr/README.md`
- `adr_numbers_are_unique` (`crates/horch-core/tests/architecture_doc.rs`) fails when 2 files in `adr/` have the same number. The 10 numbers that 2 files already share are its only exceptions. Never add one to pass: rename the new file
- A row `| TEL-05 | ...` in a spec table whose second header cell is `Requirement` or `Check` defines a requirement ID. Each ID needs a test whose name starts with the lowercase ID. `scripts/check-req-coverage.sh` reads every `specs/*.md`
- A ticket follows `specs/ticket-format.md`: 1 file `tickets/<slug>/<NN>-<name>.md`, numbered from `01` in dependency order. The `trf_02_*` tests pin the format
- No file may hold the spec-todo marker that gate step 1 searches for, and no Markdown line may start with its pending placeholder. Close the marker before you commit
- A live-check result file keeps its old tables. Append the new dated table
- In `research/schema-design/`, a statement names its source or is marked `(inference)`, and each source list marks a source as `opened` or `abstract only`. A change to a `guidance/` file also changes the skill of that database type

## Work Guidance

- Use the terms of the top-level `GLOSSARY.md`, and not the words an entry lists under "Avoid"
- A recipe names every file to change and the check for each step

## Verification

- `cargo test -p horch-core --test all architecture_doc::` after a change to `architecture.md`
- `scripts/check-req-coverage.sh` after a change to a spec table
- `cargo test -p horch-core --test all trf_02_ticket_template::` after a change to the ticket format

## User Preferences

- Run specs and run tickets are ideas. They live in `ai_docs/plans/<slug>/`, which git ignores, and do not merge into the code
- `docs/specs/` and `docs/tickets/` hold only already-tracked reference contracts. Do not commit a new run spec or run ticket there unless the operator explicitly asks to track a permanent contract

## Child KEYS Index

- None
