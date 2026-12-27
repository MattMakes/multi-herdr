# Design the architecture of a new application

## When to use it

Use it when an application is not built yet and you want its structure settled: the layers, the domain lines, the data model, and 1 deployable or several services.

Do not use it for a system that exists. `wf-architecture-optimization` measures and repairs one.

## What you get

- The layers and the allowed direction of dependencies.
- A context map and a vocabulary of the business.
- The smallest system that carries the load, with a trigger number for each scaling tool that was postponed.
- A data model with its isolation level and a fix for each race.
- A failure plan for each outside service.
- 1 thin slice, designed for the first end-to-end test, and a scope that fits the time budget.
- Your approval, with the versions of the files that you approved.

The workflow writes documents only. It changes no code.

## Before you start

- Toolchain: none.
- Access: the people who know the business terms, and your estimate of users and load.
- Cost: 9 tickets, or 10 when several teams own the application. No ticket runs a build.

## The phases

The direction of dependencies and the language come first, because each later decision uses them. The load is sized before the data model, so that the store follows from numbers. The module design and the failure plan can run side by side. The thin slice then tests the design on paper, and the cut removes what release 1 cannot carry. The approval is a phase of its own, because it needs the finished text.

Run `horch workflow show wf-design-code-architecture` for the phases with their teammates, outputs and conditions.

## Questions and gates

The workflow asks for the purpose, the stack, the users, the outside services, the source of truth, the owning teams, the evidence of demand and the time budget.

Answer yes to `many_teams` when 2 or more teams own the application. A phase then gives each context 1 owning team.

You answer 2 gates: whether the demand is checked, or the work is authorized as a risk, and whether you approve the final cut.

When the load of year 1 is far below any scaling limit, the sizing phase records that 1 indexed database is enough and postpones the rest.

## When it goes wrong

- The demand is not checked: you can still go on. The first file then records your name and the risk.
- You want changes at the last gate: the phase lists them and does not write the approval line. Repair the earlier file, then run the approval again.
- A term has 2 meanings in 1 context: draw a new line there before the data model is written.

## Next workflow

- `wf-create-app` when the idea itself is not tested with users.
- `wf-architecture-optimization` when the built system has real load.
