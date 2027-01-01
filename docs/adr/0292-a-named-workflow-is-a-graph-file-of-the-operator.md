# A named workflow is a graph file of the operator

A person can build a workflow of their own from skills. The file
`<data root>/workflows/<id>.json` holds it: each node is 1 skill with the
teammate that uses it, and a link `a -> b` means that `b` starts after `a` and
reads its report. This graph is the only stored form. `Graph::compile` makes
the `Workflow` struct of a built-in workflow from it in memory, so `show`,
`plan` and the ledger have 1 path for both kinds. A second stored form, such as
a written `workflow.yaml`, could differ from the graph that the editor shows.

The folder is in the data root, because a named workflow works in each project
of the computer, and a sandboxed worker cannot write there
([ADR 0290](0290-programs-that-horch-installs-live-in-the-data-root.md)).

## Consequences

- The store makes the id from the name at the first save. A rename keeps the
  id, because a map of a run and its tickets name the workflow by its id. An id
  never starts with `wf-`, so a named workflow cannot replace a built-in one.
- A name is free only when no other workflow has it as its name or its id,
  without regard to case. The built-in workflows count too.
- A file with a wrong form is refused at a save: an unknown key, a limit, a
  link to no node, a cycle. A graph with an unknown skill or a teammate that
  cannot write its report is a draft: it can be saved, and `list` and `search`
  leave it out and say how many.
- The conflicts and the needs that the skill graph knows are hints. They stop
  nothing, because the person can have a reason that the skill graph does not
  know.
- A save names the revision that it replaces, the digest of the file. A save
  over another revision is a conflict, so 2 open pages lose no work.
- Each node is a phase with `edits: artifact`, so nodes with no path between
  them run in parallel, each in its own worktree. Its rule tells the worker to
  commit product changes, and its Check runs the check of the repository.
- A node id has no dash. The report of a node is `<node id>-<skill>.md`, and a
  dash would let 2 nodes name the same file.
- The reports go to `ai_docs/plans/<slug>/`. The default of `slug` is the first
  of `<id>`, `<id>-2`, `<id>-3` with no old reports, so that a workflow runs
  again with no answer from the operator.
- The compiled workflow has no final steps and no hooks, and the rules V9, V13
  and V19 of a built-in workflow do not apply to it. The rules of 1 phase do.
  A copy of a built-in workflow has the final steps and the hooks of its
  original
  ([ADR 0311](0311-a-copy-of-a-workflow-names-the-phases-of-its-original.md)).
- `horch skills search` and `horch workflow search` rank workflows with the
  same code. The words of the skills in a named workflow count less than its
  own name and description.
