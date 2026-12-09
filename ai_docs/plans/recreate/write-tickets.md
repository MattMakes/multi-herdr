**Check:** none

# Write the tickets for the spec recreate

## GOAL

The folder `docs/tickets/recreate/` holds 1 ticket for each unit of work of `docs/specs/recreate.md` and 1 ticket map `MAP.md` that `horch ledger add-map --dry-run` accepts.

## CONTEXT

- The spec is `docs/specs/recreate.md` on your branch. It has no open question.
- The brief with the operator decisions is `/Users/mascott/projects/v1/multi-herdr/ai_docs/plans/recreate/brief.md`.
- The ticket format is `docs/specs/ticket-format.md`.
- The work is a clean-room rewrite. A builder must never read `/Users/mascott/projects/rea` or `/Users/mascott/projects/v1/multi-herdr/ai_docs/research/rea/`. Write this constraint into each ticket.
- No ticket adds a third-party library or program. Chrome on the operator's machine is the only exception.

## STEPS

1. Read the spec, the brief and the ticket format.
2. Split the work into units that own disjoint files. Give a `Blocked by` edge to a unit that needs the result of another unit.
3. Make the first ticket a thin end-to-end path: a fixture git repository goes from acquisition to a capability list. Later tickets add to it.
4. Put the check of nested sandbox behavior on macOS (spec, sandboxed runner) in the first ticket that touches the runner.
5. Write 1 ticket for the glossary terms and the ADRs that the spec lists under "Further Notes".
6. Write `docs/tickets/recreate/MAP.md`.
7. Run `horch ledger add-map --dry-run docs/tickets/recreate/MAP.md`. Correct each error it prints.

## CONSTRAINTS

- Change only files in `docs/tickets/recreate/`.
- Each ticket names the teammate, the files it owns, the check command and the review level.
- Do not read `/Users/mascott/projects/rea` or `ai_docs/research/rea/`.
- Do not drop your worktree before the finish step.
- If the land step fails, run `horch ledger finish` again 1 time. If it fails again, send a BLOCKED line with the exact error text.

## DONE WHEN

- `horch ledger add-map --dry-run docs/tickets/recreate/MAP.md` exits 0.

## REPORT

Send the count of tickets and the output of the dry run with `horch ledger done`.
