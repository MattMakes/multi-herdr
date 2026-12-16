# Scorecard

## Bands

Pick the band that best matches the structure, then pick the number inside
the band by how many of the gaps listed below are present.

| Score | Band | What the structure looks like |
|---|---|---|
| 9 to 10 | Top | Most teams are `stream-aligned` and own a business stream from idea to production. Every other team exists only to take load off those stream teams. Every dependent pair has a written mode, with an end or review date where the mode needs one. Load is checked and no team is overloaded. An unknown on either check is named and keeps the score at 8 or below. |
| 7 to 8 | Upper middle | Mostly stream teams and a platform that teams really use. A few gaps remain: 1 team carries too much, or some pairs have no written mode. |
| 5 to 6 | Middle | People know the 4 kinds by name, but teams are still organized by technical layer, collaborations have no end, or teams are made to use the platform. |
| 3 to 4 | Low | Component teams across the board. Most changes need several teams to act. |
| 0 to 2 | Bottom | Nobody considers team load. People are moved between short projects. Everyone talks to everyone. |

## Report format

1. The number and the band.
2. 2 to 4 sentences on why: the facts from the user's description that put
   the structure in that band.
3. The changes that reach 10, numbered. Put first the change that gives the
   most flow for the least disruption. Usually that order is:
   - declare modes and end dates (costs almost nothing)
   - remove extraneous load from stream teams (platform or automation)
   - move whole domains between teams
   - convert misfit teams
   - redraw team boundaries
4. The kind of each team and the mode of each dependent pair.

Never give a score without step 3.

## Worked example: a layer-split company

Input: 30 engineers in a UI team (7), an API team (9), a database team (3),
a test team (5) and an infrastructure team (6). Each feature needs tickets
in 4 teams.

- Score: 3, low band. Every team owns a technical layer, so every feature
  crosses 4 team boundaries and waits in 4 queues.
- Changes to reach 10:
  1. Form 3 stream-aligned teams around business areas. Each one holds UI,
     API and test skills and runs what it ships.
  2. Turn the infrastructure team into 1 platform team that offers
     self-service environments and deploys, with a product manager.
  3. Embed the testers into the stream teams. 2 of them form a temporary
     enabling pair that coaches test automation and exits on an agreed
     date.
  4. Spread the database specialists into the streams, or fold them into the
     platform if they mainly run shared database services.
  5. Write down a mode for each stream-to-platform pair (`X-as-a-Service`)
     and each coaching pair (`facilitating`, with an end date).

## Keeping the design healthy

Team structure is never finished. Watch for these signals:

- teams building their own private platform beside the official one
- wait times between teams that keep rising
- the same 2 teams in conflict again and again
- on-call that hurts

Repeated friction tells you something about the design:

| Friction | What it usually means |
|---|---|
| Joint work that never ends | The boundary between the 2 teams is in the wrong place. |
| Consumers find the offered service slow and full of red tape | The providing team does not run its offering as a product. |
| Coaching that the team resents | The need was imposed from outside, not felt by the team. |
| No contact where the architecture needs contact | An interface is forming by accident. |

Review the structure about once a quarter. Make only one intentional change
per review cycle so that you can see its effect.
