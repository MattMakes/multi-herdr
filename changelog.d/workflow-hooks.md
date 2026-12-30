- `hooks` works in a `workflow.yaml`, at the top level and in a phase.
  `horch ledger claim` gives a task the hooks of its workflow and its phase,
  also when `add-map --into` made the task. When the pane cannot run a tool hook
  of the workflow, the claim prints 1 `NOTE`.
- `horch workflow check` has the rule V20 for `hooks`. It refuses a `skip` of an
  unknown hook, a phase line that repeats its workflow, a relative path in
  `run`, and a `run` hook on a teammate whose limits do not allow it.
