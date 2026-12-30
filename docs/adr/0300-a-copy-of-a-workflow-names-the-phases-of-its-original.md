# A copy of a workflow names the phases of its original

A person can copy a built-in workflow, change the copy and send it to another
person. The copy is a graph file of a named workflow
([ADR 0292](0292-a-named-workflow-is-a-graph-file-of-the-operator.md)) with 2
more keys: `fork_of` names the original, and `phase` in a node names the phase
that the node is. The file does not hold the rule, the checks, the gate, the
review, the loop, the questions or the hooks. `Graph::compile` takes them from
the workflows in the binary and puts the changes of the person on top: the
skills, the teammate, the instructions and the links.

A full text of each phase in the file was the other way. It would let a shared
file carry a shell command in a check or a hook, and horch runs those with the
rights of the operator. A file with names only cannot do that, and a repair of
a rule in horch reaches each copy.

## Consequences

- An unchanged copy of a built-in workflow gives the same plan as the original
  for each set of answers. A test compares all built-in workflows.
- The instructions in a copy are added to the rule as a quote. They replace no
  rule, and they can add no field to a ticket.
- `fork_revision` is the digest of the original at the time of the copy. When
  the original changes later, the copy uses the new text and a hint says so.
- A phase that the person deletes acts as `--skip`: the phases after it read
  what it read. A hint names each gate, final review, hook and question that
  falls away with it.
- A changed link can take an approval or a review away from a phase. horch
  compares what each phase waits for, directly and through others, in the
  original and in the copy. A hint names each approval and review that no longer
  stands before a phase, and each phase that a review no longer waits for. It is
  no problem, because the person can want it.
- A copy of a workflow with `not_fired` keeps that mark. The original is hidden
  in the list, but a person made the copy, so the copy is listed with the words
  "not proven by a live test".
- A copy made with a newer horch can name a workflow or a phase that this horch
  does not have. It is then a draft with a problem, and no run uses it.
- An import reads the same form as a save: it refuses an unknown key, so a file
  with `checks` or `hooks` is refused. A save and an import have the same size
  limit, which comes from the limits of the graph, and both refuse a character
  that a person cannot see. U+FE0F is accepted only after an emoji or in a key
  such as 1️⃣, where it changes what a person sees. So each saved workflow can be exported and imported.
- An import replaces no workflow. The preview shows the instructions, because
  agents follow them and the check cannot judge them.
- `tasks.phase` of a copy starts with the id of the copy. The claim follows
  `fork_of` to find the hooks. A named workflow whose file is absent or broken
  is a reported hook fault.
- A copy writes its reports to the fixed paths of the original. `plan` looks
  for a free report folder only for a workflow that is no copy.
