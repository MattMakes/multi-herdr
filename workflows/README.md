# Workflows

A workflow is a multi-phase project for a fleet run. This folder is its only source of truth. `crates/horch-core/build.rs` compiles the files into the binary. [ADR 0259](../docs/adr/0259-workflows-live-as-yaml-and-guides-in-workflows.md) records the decision.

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
- A workflow that never ran for real has `not_fired: true`. `horch workflow list` hides it. `show`, `check` and `plan` read it.
- A web workflow ends with the step `demo` of `_final.yaml`.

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
