- `horch workflow` no longer reads `references/workflow.md` of a skill. An
  installed skill that ships this file no longer lists or plans as a workflow.
  Rewrite it as `<folder>/<id>/workflow.yaml` and pass `--dir <folder>`.
