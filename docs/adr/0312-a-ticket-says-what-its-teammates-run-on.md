# A ticket says what its teammates run on

A teammate file fixes 1 harness, 1 model and 1 effort. A ticket can now name
other values for each of its 2 teammates, in the field `Runs on` below
`Persona` ([ticket-format.md](../specs/ticket-format.md)). The field is the only
stored form: `tasks.ticket_snapshot` holds the ticket text, and
`tasks.fallback_reason` says which of the 2 sides is in use. A column would
repeat the text and could differ from it after a `refresh`.

`routing/runs_on.rs` answers what is possible for a teammate on this computer
and what it loses on another harness. The commands that queue a ticket,
`horch spawn` and automatic spawning use that 1 answer. A page that offers the
values reads it from there too, so it never offers what a start refuses.

## Consequences

- A choice is exact. The `fallbacks` of the teammate file do not replace it.
  When its pool is empty the spawn is refused, and the ticket moves to its own
  fallback by the present rules ([ADR 0248](0248-a-task-changes-its-persona-after-2-failed-attempts-and-a-requeue-after-them-needs-a-change.md)).
- The fallback can be the same teammate with another choice. The attempts
  before the move do not count against it.
- On another harness the teammate keeps its instructions and its skills, and it
  takes the permissions of a generic teammate of that harness. The session
  record names that teammate in `via`, so a resume finds the same permissions.
  What falls away does not stop the start. It is printed when the ticket is
  queued and at a start by hand, and it is in the event of an automatic start.
- A teammate with `sandbox`, `spawn_only` or `horch_access: report` is refused
  on another harness. These are safety limits that only its own harness keeps.
- A worker claims only a ticket with the choice that it was started for. Thus
  `horch spawn` reserves the next ticket before the start when that ticket has
  a choice, and a worker on the defaults leaves such a ticket alone.
- The worker row does not store the choice. Instead `horch ledger refresh` and
  `horch ledger fallback` refuse to change the choice or the teammate of a
  ticket while a worker
  that started for it is on its way, and they name the worker to stop. A column
  would hold a second copy of the choice for the short time of a start.
- A resumed session reserves its own ticket and takes no other while that ticket
  is open. It runs on the choice of that ticket, which another ticket can lack.
- `map/strict_fields.rs` names the fields that horch never skips in silence. Text
  that means such a field but is no right line of it refuses the ticket. The default would
  start another model than the text asks for, and nobody would see it.
- `horch spawn --model` or `--effort` against the ticket is refused. The ticket
  is the record of what was asked, so the repair is to change it and to run
  `horch ledger refresh`.
- The known models of a harness are those of its teammates, those of the price
  table, and those that the harness lists itself when it has a command for that
  (Codex, Antigravity and Ollama). A model that none of the 3 knows is refused.
- `Approved` is text, so an agent can write it. `horch ledger status`, the
  commands that queue the ticket and `horch spawn` name each approval that no
  workflow of the operator shows, so nobody adds one in silence.
