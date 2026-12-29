# Recipe: add a workflow

## When

You want a new multi-phase project that a fleet run can plan with
`horch workflow plan <id>`.

## Before you start

- [workflows/README.md](../../workflows/README.md): the rules of the folder.
- [ADR 0259](../adr/0259-workflows-live-as-yaml-and-guides-in-workflows.md):
  why a workflow is YAML and a guide.
- Run `horch workflow list`. When a workflow already covers the request, change
  that one.

In the steps, `wf-<name>` is the id, for example `wf-refactor`. Run each
command from the repository root.

## Steps

1. Copy the folder of the closest workflow to `workflows/wf-<name>/`. It holds
   `workflow.yaml` and `guide.md`. Set `id:` to the folder name. Add
   `not_fired: true`, which hides the workflow from `horch workflow list`
   until step 7.
2. Write `workflow.yaml`. The structs in
   `crates/horch-core/src/workflows/schema.rs` are the schema, and an unknown
   key is an error. Give each question a `default` or `required: true`. Give
   each phase its `inputs`, its `artifact` and its `checks`. Name the phase that
   judges the whole product in `final_review`. A workflow that changes a web
   page sets `web:` and ends with the step `demo` in `final:`.
3. Write `guide.md` with these headings: `## When to use it`,
   `## What you get`, `## Before you start`, `## The phases`,
   `## Questions and gates`, `## When it goes wrong` and `## Next workflow`.
   Repeat no table of the YAML, and point to `horch workflow show wf-<name>`.
4. Check the folder. `--dir` reads the folder and not the compiled-in copy.

   ```bash
   cargo build --workspace --bins
   ./target/debug/horch workflow check wf-<name> --dir workflows --tools
   ./target/debug/horch workflow plan wf-<name> --dir workflows --dry-run
   ```

   The first command of `horch` prints `1 workflows, 0 problems.` The second
   prints the questions and the phases, and ends with
   `Dry run: <n> phases (<m> gates). Nothing was written.` A question with no
   default needs `--answer <question>=<value>`.
5. Add the id to the lists of `crates/horch-core/tests/workflow_coverage.rs`:
   `IDS`, and `WEB` for a web workflow. The workflow has a hook before
   `horch ledger finish` and one after the check, as the other workflows do.
   Each teammate and skill is in a workflow, or has a line with a reason in
   `crates/horch-core/tests/fixtures/workflow_coverage/`. Delete the line when
   your workflow uses it. Check:
   `cargo test -p horch-core --test all workflow_coverage::` and
   `cargo test -p horch-core --test all workflow_yaml::`.
6. Add the fixture that `fire.fixture` names, in
   `scripts/live/workflows/<fixture>/`, with its oracle in
   `scripts/live/workflows/<fixture>.oracle/`. A fixture is a few files and
   needs no network. An existing fixture can serve. Check:
   `scripts/live/workflow.sh --self-test`, which uses a stub in place of the
   model.
7. Fire the workflow 1 time:
   `scripts/live/workflow.sh wf-<name>`. It starts a real fleet and costs a
   paid run, so it needs a ticket that grants it. Read
   [the workflows family](../live-checks/README.md#the-workflows-family). When
   the result is `Verdict: pass`, remove `not_fired: true`.
8. Add a changelog fragment in `changelog.d/`, and run the gate:
   `HORCH_REQUIRE_GIT=1 HORCH_REQUIRE_SQLITE=1 just gate`.

## Files this recipe touches

| file | change | required or optional |
|---|---|---|
| `workflows/wf-<name>/workflow.yaml` | the workflow | required |
| `workflows/wf-<name>/guide.md` | the guide | required |
| `workflows/_final.yaml` | a new shared final step | optional |
| `crates/horch-core/tests/workflow_coverage.rs` | `IDS` and `WEB` | required |
| `crates/horch-core/tests/fixtures/workflow_coverage/*.txt` | lines that are no longer exceptions | when the workflow uses a listed teammate or skill |
| `scripts/live/workflows/<fixture>/` and `<fixture>.oracle/` | the fixture | when no fixture fits |
| `docs/live-checks/workflows/wf-<name>.md` | the result of the fire | written by the script |
| `changelog.d/<slug>.md` | 1 fragment | required |

`workflows/` must not hold an `AGENTS.md`: `crates/horch-core/build.rs`
compiles the folder into the binary.
