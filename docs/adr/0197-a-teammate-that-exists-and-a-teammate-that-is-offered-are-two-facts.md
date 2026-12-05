# A teammate that exists and a teammate that is offered are 2 facts

A teammate file states `offered: false` when the orchestrator must not be
offered that teammate. The teammate still exists: horch loads it, checks it
and launches it for the code that owns it. The key was `hidden: true`, and
that word read as "not registered". The skill-intake installer followed that
reading: it refused to attach an imported skill to an orchestrator with the
message "not on the roster", although the orchestrator has a file and the
request was to change it.

A check now asks the question it means. "Is this teammate offered?" is asked
by the roster text, by routing and by the fallback rules. "Does this teammate
exist?" is asked by the installer.

## Consequences

- `offered` is true when a file does not state it. The parser refuses the
  old `hidden` key and names the new one, so an old file fails with a fix
  and not with "unknown field".
- `horch route` reports the exclusion reason `not_offered`. `horch teammates`
  lists these teammates under "NOT OFFERED".
- The installer accepts every teammate that has a file, offered or not. It
  refuses 2 cases and gives the reason for each: a name with no file, and an
  intake role (`base: report-worker`). An imported skill is never attached
  to a role that judges imports.
