# The claim tells a worker of a phase not to wait between 2 gates

A worker of a workflow run that sent a QUESTION waited for the operator, often
for hours, although a safe option existed. An audit of the 31 workflows found
223 places where a phase can ask. In 91 of them an option keeps what the
operator has. So the claim of each task with a phase prints 1 general text: take
the safe option, record the choice under "Open points", and send a QUESTION and
wait only in the cases that the text names.

The text is in the output of `horch ledger claim`, and not in the ticket. horch
writes the ticket of a phase, the fix ticket of a review loop and the ticket of
a fan-out in 3 different places, and only the claim reaches all of them. A text
in the ticket of the phase does not reach the fix ticket, and a fix ticket is
where a run waited.

The text says that it wins over the ticket, because a ticket still orders a
QUESTION in many places. To change each place was rejected: a new workflow can
bring the order back. A place gets its own words only when the ticket orders the
unsafe option, for example to write no model.

The same audit found fix tickets whose `Own` had only a document, although the
fix was in code: a phase with no `--scope` owns only its report. So a fix task
also owns each file that the tasks of its fix phases changed. To make `--scope`
a must was rejected, because nobody knows the files before the first phase.

## Consequences

- A task with no phase does not get the text. Comment sweeps and code reviews
  are such tasks.
- The ticket file, its seal and the `LOAD FIRST` skills do not change. A person
  who reads only the ticket does not see the text.
- A finding that no fix can close stays an open line, so it can cost 1 fix round
  before horch asks the operator at the gate after the last round.
- A file that the review itself made is not in the `Own` of the fix task,
  because no task of a fix phase changed it.
