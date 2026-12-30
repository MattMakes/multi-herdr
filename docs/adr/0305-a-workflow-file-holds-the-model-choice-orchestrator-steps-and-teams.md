# A workflow file holds the model choice, orchestrator steps and teams

The graph file of a named workflow ([ADR 0292](0292-a-named-workflow-is-a-graph-file-of-the-operator.md))
can say on which harness, model and effort a teammate runs, and a node can be a
step of the orchestrator or a team. `horch workflow plan` writes them as the
ticket fields `Runs on`, `Orchestrator`, `Member`, `Teamwork` and `Fan-out`
([ADR 0302](0302-a-ticket-says-that-the-orchestrator-or-a-team-does-it.md)).

The version of the file stays 1. The kind of a node is the key that it has:
`orchestrator`, `team`, or neither for a step. An old file has none of the new
keys, so it keeps its bytes, its plan and its tickets. An older horch refuses a
file with a new key, because an unknown key is an error.

The ledger has the only checks. The compile writes the ticket fields of a node
and gives them to the functions that `add-map` uses. A second set of rules here
would drift, and a plan would then pass in the editor and fail in the queue.

A node of a team becomes 1 to 3 phases: the plan of a lead, the work, and a
report that combines the others. The ticket of each of them names its node, so
the board can join them again without a new column in the ledger.

## Approval of a model

`approved: true` in the file stands for a decision of the operator. The page
can add it, because its write token is only in the page of the operator. A
terminal that is no fleet pane can add it too. A fleet pane can keep an
approval that the stored file has, and cannot add one. An approval belongs to 1
node, 1 teammate, 1 harness and 1 model, so a change of one of them needs a new
one.

An import and a copy drop each approval and name its node. A file of another
person must not spend the money of the operator.

`horch ledger status` compares the approvals of a ticket with those of its
workflow, for the whole workflow and not for 1 phase, because the tickets of a
team come from a map and share the phase.

## Consequences

- This rule stops a mistake of an agent, and not an attack. An agent with the
  rights of the operator can write the file itself.
- The words of the operator go into a ticket as a quote, and a name in the file
  can hold no space and no backtick. So no text of a file adds a field.
- A team that nobody plans is shown as reports only.
- A phase of a built-in workflow that a map replaces takes no choice, because
  no teammate runs that ticket.
- A save refuses a file over the limit of an import. Before, only an import
  did.
