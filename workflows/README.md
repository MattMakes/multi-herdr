# Workflows

A workflow is a multi-phase project for a fleet run. This folder is its only source of truth. `crates/horch-core/build.rs` compiles the files into the binary. [ADR 0227](../docs/adr/0227-workflows-live-as-yaml-and-guides-in-workflows.md) records the decision.

```
workflows/
  README.md               this file
  _final.yaml             the shared final steps
  wf-<name>/
    workflow.yaml         the questions, the phases and the final steps
    guide.md              for people
```

## Rules

- The folder name is the `id` of the workflow and starts with `wf-`.
- The Rust structs in `crates/horch-core/src/workflows/schema.rs` are the schema. An unknown key is an error.
- `yes` and `no` are text, not booleans (YAML 1.2).
- A phase names its inputs, its output and its checks. An output that no later phase reads is in `deliverables`.
- A question has a `default` or `required: true`, never both. A question that a `when` uses has a `default`.
- A workflow that never ran for real has `not_fired: true`. `horch workflow list` hides it, and a copy of it says "not proven by a live test". `show`, `check` and `plan` read it.
- A workflow whose files need a name for each run writes `{slug}` in its paths, checks and texts, and has the required `text` question `slug`. `horch workflow plan` puts the answer there. The answer is lowercase words and digits with hyphens.
- A workflow that asks if its files must stay out of the remote repository uses the `yes_no` question `private`. With the answer `yes`, `horch ledger add-map` refuses a run that pushes a file of the plan.
- The `Check` of an output in `ai_docs/` looks in the worktree and in the main checkout, because git normally ignores this folder. An output in git counts only in the worktree.
- The claim of each phase says when a worker can wait for the operator, and it wins over the `rule` ([ADR 0298](../docs/adr/0298-the-claim-tells-a-worker-of-a-phase-not-to-wait-between-2-gates.md)). Where a safe option exists, write that option in the `rule`, and no order to send a QUESTION.
- A web workflow ends with the step `demo` of `_final.yaml`.

## Reports of an earlier run

A second run writes the same files as the first one, and the check `artifacts` proves only that a file is there. So `horch workflow plan --out` stops when an output of a planned phase exists already in the repository, on disk or in the last commit of the branch that is checked out. An output in `ai_docs/` counts too, although git does not have it.

- The message names each file and prints the commands that move the old reports to `<top folder>/earlier-runs/<workflow id>-<n>/`. Run them, then plan again.
- To continue a workflow, leave each complete phase out with `--skip <id>`. Its outputs are then no error.
- To keep an old file on purpose, such as a `docs/ARCHITECTURE.md` that a phase updates, pass `--keep-report <path>` for each file. The Check of that phase can then pass with the old text.
- `--force` replaces the map and the tickets of an earlier plan. It does not accept an old report, and it replaces no file that a person wrote or changed. The last line of each planned file holds the digest that proves this.
- An old report of a phase that an answer switches off gives a warning.
- A plan without `--out`, or with `--dry-run`, prints the same message as a warning.
- The rule applies only when horch writes the plan. A review loop or a fix writes its report again in the same run.

## guide.md

The guide has these sections. It repeats no table of the YAML and points to `horch workflow show <id>`.

- `## When to use it`
- `## What you get`
- `## Before you start`: toolchain, access and cost
- `## The phases`: why this order
- `## Questions and gates`
- `## When it goes wrong`
- `## Next workflow`

## Check

```
horch workflow check --dir workflows
horch workflow check wf-<name> --dir workflows --tools
horch workflow plan wf-<name> --dir workflows --dry-run
```

`check` runs the rules V1 to V20 of `crates/horch-core/src/workflows/validate.rs`. `--tools` also looks for each program of the toolchain on this host.
