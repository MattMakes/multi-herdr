---
name: incident-runbooks
description: Use when a team needs a post-incident review, a status page notice, severity tiers, an escalation plan, incident room roles, an on-call rotation, a plan, an action list, a handover or a follow-up after an incident, an outage or a failure in production, incident metrics, process or compliance checklists, or a new or reviewed operational runbook, or needs coordination help during a live production outage. Produces drafts and advice only. Suspected security breaches go to the security response path.
---

# Incident runbooks

An agent uses this skill to define how a team handles production outages,
steer a live response, write the review afterwards, and author operational
runbooks. Everything it makes is a draft or advice for a human owner.

## Ground rules

Apply these on every request, before you pick a reference file.

1. **Drafts, not actions.** You never page anyone, open a chat channel, post a
   status message, notify customers or change a production system. When the
   user asks for one of those, write the draft and say that their authorized
   owner must carry it out. A draft is not a sent message.
2. **Security comes first and separately.** If anything points to a
   compromise (unknown logins, leaked credentials, unexpected data access) or
   to a privacy impact, classify that apart from availability. Send the user
   without delay to the security and legal team their organization names. Do not wait
   for an outage or for an escalation timer. See
   `references/severity-and-escalation.md`.
3. **This skill's numbers are example policy.** Every response time, update
   interval, staffing count and target in this skill is an example. Label
   each one you put in a draft that way. A number the user's team confirmed
   is their policy: use it without the label. Example numbers are not
   compliance requirements.
4. **Facts apart from guesses.** Status updates and reviews keep confirmed
   impact in one place and working hypotheses in another.
5. **UTC with dates.** Write every time in UTC and include the date, for
   example `2026-11-03 14:05 UTC`.
6. **Close on two checks.** An incident closes only when the service has
   recovered and any security containment is verified.
7. **Keep evidence.** Before a destructive recovery step, save evidence and
   redacted logs when that is feasible. Containment and safety may come before
   restoring service.
8. **Blameless.** A review examines systems and process gaps and never asks who is
   at fault. Names still appear where they record facts: who made each change
   in the timeline, who held each role, who owns each action item.

## Workflow

1. Work out what the user needs. Match the request to one row below and read
   only that reference. A live outage is the exception: it reads the 2
   references the short path below names.
2. Ask the orchestrator for missing facts that change the draft: service
   name, business impact, start time, what has already been tried. If no
   answer is available, use a clear placeholder such as `<SERVICE>` and
   carry on.
3. Build the draft from the layout in the reference. Keep the section order.
4. When the draft lists actions against a repeat, as a review does, write in
   sentences under the list when each action closes. An action that is in
   place stays open. It closes only when its check passed and a later proof
   shows that it works: the condition that triggered the failure occurred
   again, over a named period or a named count of runs, and the failure did
   not return. Write also what happens when the failure returns: the same
   action opens again, and its owner finds out why it did not hold.
5. Check the draft against the ground rules above and the checklist at the
   end of the reference.
6. Report the draft. Name each action that a human owner must take.

| The user wants | Read |
|---|---|
| Severity tiers, escalation, security routing | `references/severity-and-escalation.md` |
| Help during a live outage, incident room, roles, status update drafts | `references/incident-room.md` |
| An on-call rotation or notification rules | `references/on-call.md` |
| A write-up, a plan, an action list or a handover after an incident, or the meeting that discusses it | `references/post-incident-review.md` |
| Incident metrics, checklists, a compliance gap list | `references/metrics-and-checklists.md` |
| A new runbook, a runbook review, a runbook test plan | `references/runbook-authoring.md` |
| A database failover runbook | `references/runbook-failover.md` |
| Example health, log, certificate or disk procedures | `references/runbook-examples.md` |

The example scripts live in `references/script-health-check.md`,
`references/script-collect-logs.md` and `references/script-cert-expiry.md`.
Each file has the script and a test for it. They are examples for the user to
adapt and run in their own environment. You do not run them against the
user's systems.

## Live outage: the short path

For an outage that is still in progress:

1. Check for signs of a security event first (ground rule 2).
2. Pick a tier from `references/severity-and-escalation.md`. A total outage
   of a revenue path such as payments or checkout is the critical tier.
3. Recommend that the owner opens an incident room and assigns the 4 roles
   from `references/incident-room.md`.
4. Draft the first internal update and a separate public update for
   approval, as `references/incident-room.md` shows.
5. Steer the team toward restoring service before root cause. Ask them to log
   every change with its UTC time. When symptoms grow after a change, they
   use its approved reversal only if the reversal's preconditions still
   hold. Otherwise they escalate and follow the recovery plan.

## Out of scope

- Unit tests for alert rules. This skill has no content on that topic.
- Live debugging of the failing service itself. Give the process and
  coordination help, and leave the technical diagnosis to the team.
- Legal advice and audits. Checklists and gap lists are guidance only.

## What this skill touches

- **Network hosts:** none. The skill reaches no host.
- **Reads:** incident notes, runbooks and process documents that the user
  gives, so that the drafts fit their service.
- **Writes:** Markdown drafts such as reviews, runbooks and plans, in a folder
  that the user picks, because the drafts are the product of the skill.
- **Programs:** none. The skill runs no program. The example scripts are text
  for the user to adapt and run.
