# Reorganization playbook

Use this when the user wants to restructure teams to reach a target
architecture.

## Why team design comes first

Systems copy the communication paths that people actually use: chat, code
review, meetings. The reporting chart matters much less. So:

- Design the teams before the system, so that the architecture you want is
  the path of least resistance.
- Have architects review a reorg as they would any architecture decision.
- When the planned teams and the planned architecture pull in different
  directions, expect the teams to decide the outcome, and say so.

## Sequence

1. Draw the architecture you want, at the detail of a context map.
2. Design the team layout that matches it. Review that layout like
   architecture.
3. Explain the reason for the change before you announce who moves where.
4. Restructure a maximum of two teams in each wave. Stand up the new team
   first. Extract its code afterwards.
5. Within days of each move, point everything at the new owner: repos,
   code-ownership files, build and deploy pipelines, on-call schedules,
   dashboards, budget codes and chat channels.
6. For each handover, record a temporary mode between the previous owner
   and the next owner, with a date.
7. Run the load survey and look at the flow metrics again after roughly 6
   weeks and roughly 12 weeks.

## Warnings

- Do not change everything at once.
- Do not rename teams without moving ownership.
- Do not split the code while teams still share tables. Each table has 1
  owner, and others use an interface that can change independently. Separate
  database servers only when a real constraint needs them.
- Do not leave managers' incentives as they were.

To change the kind of an existing team, use the conversion table in
`team-kinds.md`.
