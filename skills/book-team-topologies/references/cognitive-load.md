# Cognitive load

## 3 kinds of load

| Load | Examples | How to handle it |
|---|---|---|
| Intrinsic | The skills the work itself requires | Hiring and training |
| Extraneous | Friction in delivery: flaky environments, manual deploys, slow builds | Remove it first, through the platform and automation |
| Germane | Thinking about the domain and the design | Protect it. It should get most of the team's time |

## Measuring load

Start with 1 anonymous question, answered on a scale of 1 to 5: "Can we
respond to our work well and in time?"

- Average below 4, or answers spread widely: look deeper.
- You may add a short survey of your own. Cover:
  - confidence about what the team owns
  - time spent waiting on other teams
  - tooling
  - fairness of on-call
  - context switching
  - how fast new members get productive
  - slack time for improvement

Read clusters of low answers like this:

| Low answers cluster around | Likely cause |
|---|---|
| Ownership confidence, context switching | Too many domains |
| Waiting on other teams | A boundary problem |
| Tooling, onboarding | Extraneous load |
| On-call fairness | On-call scope too wide |

## Domain limits

Write down every domain in the team's care. Tag each one simple,
complicated or complex.

Every domain has exactly 1 owning team, and no complicated domain is divided
between teams. A domain with no owner gets a home, moves into the platform or
is retired.

These counts are prompts to investigate, not proof of overload:

- more than 3 simple domains in a team
- more than 1 complicated domain
- a complex domain plus anything more than 1 simple domain

Past a count, check the measured load (survey and overload signs), the
domain's dependencies and the capacity of the team that would receive it.
Move a whole domain only when all 3 support the move.

### Example: a team past a count

One team looks after a new rewards program (complex), payroll calculation
(complicated) and a contact page (simple).

Answer: this mix is past a count. Measure the team's load, map what payroll
calculation depends on and find a team with capacity. If they support a move,
hand payroll calculation over in full. The team keeps the rewards program and
may keep the contact page.

## Signs of overload

- parts of the code that nobody in the team understands until they read
  them again
- improvement work that slips every sprint
- people each carrying 3 or 4 parallel tasks
- estimates padded for safety
- people dreading on-call
- the same 1 person pulled into every incident
- quality swinging up and down after each push for speed
- the conviction that new hires will solve the problem

## Responses, in order

1. Hand an entire domain to a team that has capacity for it.
2. Cut extraneous load.
3. Split the software, then split the team along the new seam.
4. Last: add people, and keep each team at about 9 or fewer, the team-size
   limit that *Team Topologies* gives.

Warn that adding people first raises coordination cost immediately. A team
that would grow beyond about 9 should be split into 2 teams whose boundaries
you design on purpose.

### Example: an overloaded team that wants to hire

A team averages 2.4 on the load question. Each member has 5 open tasks. The
manager asks for 5 new hires.

Answer: start by handing an entire domain to a team with capacity. Next, remove
extraneous load. Then split the software. Hiring comes last. With 5 more
people the team would pass about 9, so plan 2 teams with designed boundaries
instead of 1 large one.
