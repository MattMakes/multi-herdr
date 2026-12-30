# Post-incident review

## Document layout

Keep these sections in this order, also in a short review. Add no section and
merge none. Use placeholders for facts you do not have.

```markdown
# Post-incident review: <short title>

| Field | Value |
|---|---|
| Incident date | <YYYY-MM-DD> |
| Severity tier | SEV<N> |
| Duration | <minutes> (<start> to <end> UTC) |
| Led by (commander) | <name> |
| Written by | <name> |
| Document state | Draft |

## Executive summary
<2 or 3 sentences: what broke, for how long, who was affected, how it was fixed.>

## Impact
- Customers affected: <count or share>
- Duration of impact: <minutes>
- Revenue impact: <estimate or "unknown">
- Data impact: <none, or what was lost or exposed>
- Security or privacy concern: <none, or the facts and who must act now>
- Service level: <which objective was missed, by how much>

## Timeline (UTC)
| Time (UTC) | Event |
|---|---|
| <YYYY-MM-DD HH:MM> | <event> |

## Root cause
<The technical cause, written as a chain of system events.>

## Detection
<How the team learned of it, how long that took, what would have caught it sooner.>

## Response
### What went well
- <item>
### What to improve
- <item>

## Contributing factors
- <A system or process condition that made the incident possible or worse.>

## Follow-up actions
| Ref | What to do | Owner | Priority | Due date | Progress | Proof |
|---|---|---|---|---|---|---|
| FA-1 | <action> | <owner> | P1 | <YYYY-MM-DD> | Open | <check that shows it is in place>; <the triggering condition> occurred again <count> times, or by <YYYY-MM-DD>, without the failure |

An action that is in place stays Open. It closes when its check passed and <the condition that triggered the failure> occurred again, <over a period or a count of runs>, without the failure. If the failure returns, the same action opens again, and its owner finds out why it did not hold.

## What we learned
- <item>

## Appendix
- <links to dashboards, chat log, tickets, changes>
```

Rules for the content:

- Contributing factors name systems and process gaps ("the config had no
  expiry alert", "deploys skip the cache check"), never a person.
- Keep confirmed facts apart from what is still a theory.
- Every time is UTC with the date, also at both ends of a range and in a
  notice. Convert local times, and do not repeat them.
- A public notice is a separate file, marked "draft, needs approval". It says
  what customers could not do and from when to when, and not the cause, the fix
  or later checks. Leave out each harm that nobody has confirmed, also as an
  "if" or a request to contact support, and name it in your report instead.

Example: search is down for 47 minutes after a cache config expires. The
timeline runs from the first alert to recovery, with each change logged. The
root cause chain runs from the config expiry to cache misses to overloaded
search nodes. A contributing factor is the lack of an alert on config expiry.
Action items cover an expiry alert, a check in the deploy pipeline and a
runbook update, each with an owner, a due date and a proof.

## Review process

Deadlines after the incident closes (example policy):

| Tier | Review |
|---|---|
| SEV1 | Within 48 hours |
| SEV2 | Within 1 week |
| SEV3 | Within 2 weeks, optional |
| SEV4 | Not required |

Meeting:

- Length: 60 to 90 minutes.
- Must attend: incident commander, technical lead, scribe, owners of the
  affected services. May attend: communications lead, support, product,
  anyone who wants to learn.
- Agenda: step through the timeline and the cause, list strengths and gaps,
  agree action items, lessons.

Principles:

- **Blameless:** ask what made the mistake easy, not who made it.
- **Factual:** stick to what the data and logs show.
- **Forward-looking:** aim at prevention.
- **Complete:** cover detection, response and communication, not only the bug.
- **Actionable:** each finding leads to an action or an explicit decision not
  to act.

Action items:

- Log every item in the issue tracker of the team. Give it an owner, a
  priority level and a deadline.
- Review all open items once a month until they are closed.
