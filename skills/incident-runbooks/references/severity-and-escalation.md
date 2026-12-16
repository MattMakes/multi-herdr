# Severity tiers, escalation and security routing

All figures here are **example policy**. Put that label at the top of every
table you hand to a user. The team sets its own numbers.

## Severity tiers

Use 4 tiers, SEV1 (critical) to SEV4 (low). For each tier give: impact, 3 to 4
examples written for the user's own business, first response time, status
update interval, who is paged, where communication happens, and the target
for mitigation.

| Field | SEV1 critical | SEV2 major | SEV3 moderate | SEV4 low |
|---|---|---|---|---|
| Impact | Whole service down for all users, or a data breach that is confirmed or suspected | An important feature is down, or latency is more than 5x the normal level | A small feature works badly, a workaround exists | Cosmetic problem, no real effect on users |
| First response | 5 minutes | 15 minutes | 1 business hour | Next business day |
| Status update interval | 15 to 30 min | 30 to 60 min | Once a day | No updates, the ticket is enough |
| Paged | Primary and secondary on-call, incident commander | Primary on-call | Nobody, owning team gets a ticket in hours | Nobody |
| Channel | Incident room, status page, leadership note | Incident room on request, status page if users notice | Team channel and ticket | Ticket |
| Mitigation target | 1 hour | 4 hours | Fix in 1 business day | Planned work |

Write examples in the user's terms. For a small online shop that takes orders:

- SEV1: nobody can complete checkout. Payment card data may have been exposed.
  The whole site returns errors.
- SEV2: order confirmation emails stop. Product search takes 10 seconds.
  Staff cannot see new orders in the back office.
- SEV3: the gift note field fails to save. Order history loads slowly for some.
  Discount codes fail for 1 product range.
- SEV4: a wrong image on the about page. A typo in the footer. A misaligned
  button on 1 browser.

When the user gives no numbers, keep the ones above and keep the label.

## Escalation plan

Give 4 levels. For each, say how to reach the person, what they do, and when
the incident moves up.

| Level | Who | Reach by | Duties | Move up when |
|---|---|---|---|---|
| 1 | On-call engineer | Paging tool | Acknowledge, assess, start mitigation | Not mitigated in the tier target, or needs skills they lack |
| 2 | Team lead or subject expert | Page and phone | Deep technical work, decisions on risky changes | Needs cross-team help, budget or a customer decision |
| 3 | Engineering management | Phone | Pull in other teams, approve big trade-offs | Business, legal or public impact |
| 4 | Executive on-call | Phone | External statements, business decisions | Top level |

Paging timeline (example policy). This is the only paging timeline in the
skill. Every timer counts from the moment the incident is declared.

| Elapsed | SEV1 | SEV2 |
|---|---|---|
| 0 min | Page primary on-call, secondary on-call and incident commander together | Page primary on-call |
| 5 min, no acknowledgement | Page all 3 again and page the engineering manager | Page secondary on-call |
| 15 min, no acknowledgement | | Page the engineering manager |
| 30 min, not mitigated | Page the team lead | |
| 1 hour, not mitigated | Page the executive on duty and engineering management | Page the team lead |
| 2 hours, not mitigated | Call in all of engineering | |
| 4 hours, not mitigated | | Page engineering management |

SEV3 and SEV4 page nobody. The owning team gets a ticket.

## Security and privacy routing

Classify security and privacy impact on a separate axis from availability.
Signs include unknown admin logins, credentials in the wrong place, unexpected
data exports, malware alerts and changes nobody can explain.

When any sign appears:

1. Say plainly that this is a possible security incident, whatever the
   availability state. "No outage" does not lower it.
2. Tell the user to bring in the security and legal team their organization names
   now. Do not wait for an outage, for a timer or for the escalation schedule.
3. Advise them to keep evidence: do not wipe, reboot or rebuild affected
   systems unless the security responders say so.
4. Keep your help to coordination. The security team owns containment.

A suspected breach counts as SEV1 when it is listed as SEV1 above, but the
security path starts at once in every case.

## Check before you hand it over

- Every number is marked as example policy.
- Examples fit the user's business.
- Security signs route to the security path at once.
