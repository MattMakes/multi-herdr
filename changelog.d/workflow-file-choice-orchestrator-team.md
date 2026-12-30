- A workflow of yours can say for each step on which harness, model and effort
  its first and its fallback teammate run. It can also hold a step that the
  orchestrator does and a team. `horch workflow plan` writes them into the
  tickets, and `horch workflow save --help` lists the keys of the file.
- `horch workflow choices <teammate>` lists the harnesses, models and efforts
  that a teammate can have on this computer.
- Only you can approve a model in a workflow file. A pane of the fleet cannot
  add an approval, and an import and a copy drop it.
- `horch workflow check <id>` also prints the hints of the workflow.
