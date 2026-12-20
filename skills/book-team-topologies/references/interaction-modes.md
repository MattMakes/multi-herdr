# Interaction modes

## The 3 modes

Every pair of teams that depends on each other uses exactly 1 mode. Ask the
user to choose it and write it down.

| Mode | What it is | Limits |
|---|---|---|
| `collaboration` | 2 teams join forces for a while to find out something neither knows yet. | Costly for both teams. Set the end date up front. No team runs more than 1 collaboration at once. |
| `X-as-a-Service` | A provider team offers something that a consumer team uses with almost no back-and-forth. | Normal use works without filing a ticket. |
| `facilitating` | A helper team, in practice almost always an enabling team, builds a skill in another team. | The helper owns no deliverables. Needs an end or review date. |

Words like "sync", "alignment" or "working closely" with no mode behind them
mean the mode is undeclared. Name that as a source of friction and ask for a
real mode.

## Time limits for collaboration

Suggested lengths:

- short discovery: about 2 to 4 weeks
- co-designing a new platform feature: about 4 to 8 weeks
- a large move of a team boundary: about 6 to 12 weeks, with a review at
  the midpoint

Spend the last week making the interface contract, the runbook and the
ownership map solid.

When the time box closes, pick 1 of these 3 outcomes and nothing else:

1. Move to `X-as-a-Service`, since both teams now know the interface well.
2. End the joint work, since the teams found what they set out to find.
3. Extend it one time only, by a deliberate decision that sets a fresh goal.

A collaboration that just keeps going is not allowed. Renewing for a
second time suggests that the team boundary is in the wrong place.

### Example: ending a collaboration

The checkout team and the payments platform team have shaped a refunds API
together for 6 weeks. For 10 days nobody has asked for an API change, and
the recent changes only added fields.

Answer: move to `X-as-a-Service` now. Spend the last week fixing the API
contract and runbook. Write down the switch, together with a date for
reviewing it.

## Service interface checklist

For `X-as-a-Service` to keep coordination cheap, the provider should have:

- [ ] a quick-start guide with which a newcomer makes a successful call
      within 1 day
- [ ] reference documentation generated from the actual schema
- [ ] published versions, with a stated window before an old version is
      retired
- [ ] error messages that say which action the consumer should take
- [ ] a status page and an incident channel
- [ ] 1 well-known path for requests, and a promised time within which
      requests are triaged
- [ ] if the provider counts adoption, it tells consumers it does so and
      counts only which teams use the service, not what they do with it

If consumers still need meetings with the provider for ordinary use, the
pair is in fact collaborating. The provider makes the interface better, or
the 2 teams change the mode as a deliberate decision.

## Planning a coaching engagement

When an enabling team coaches a stream team, plan 6 phases:

1. Watch how the stream team works. Describe the missing skill in the words
   the stream team uses. Put the goal, the exit criteria and the leaving
   date on 1 page.
2. Agree a weekly rhythm, for example 2 or 3 pairing slots and 1 workshop,
   all inside real work.
3. Coach on real backlog items. The stream team members type.
4. Leave lasting artifacts: templates, runbooks, checklists.
5. In the last third, halve the coaches' time.
6. Leave on the date. About a month or six weeks afterwards, verify the
   exit criteria again.

Incidents in the coached team never page the coach. An extension always
needs a fresh written brief.

## When to change mode

| Signal | Move |
|---|---|
| Interface change requests are now rare and do not break consumers | `collaboration` to `X-as-a-Service` |
| A consumer needs a new kind of capability and its requests go back and forth without result | A short `collaboration` with a date, then back to `X-as-a-Service` |
| The provider joins the consumer's weekly planning as a habit | Collaborate openly or fix the interface |
| The coaching goals have been reached | Stop the coaching |
| A collaboration was renewed twice | Re-examine the team boundary |
| Several consumers request one identical feature | Build it as a platform capability offered `X-as-a-Service` |

Change the mode before you change a boundary. A mode change is cheaper.
