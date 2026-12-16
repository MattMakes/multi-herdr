# Incident room, roles and live workflow

You plan and draft. The user's people open channels, page and post updates.

## When to open a room

- SEV1: always, as soon as the incident is declared.
- SEV2: when the on-call engineer or the commander asks for it.
- Lower tiers: work in the team channel and the ticket.

## Setup

- 1 chat channel only for this incident. Its name holds the date and a short tag, for example
  `inc-20261103-payments-errors`.
- 1 voice bridge for the responders, plus a phone dial-in as a backup if chat
  or the bridge fails.
- Channel rules:
  - Only incident talk in the channel.
  - Side topics go in threads.
  - Start each message with your role, for example `[TECH]` or `[COMMS]`.

## The 4 roles

| Role | Duties | How to pick |
|---|---|---|
| Incident commander | Owns the response. Sets priorities, assigns work, approves every production change, decides when to escalate and when to close. Does not debug. | The first senior responder, or the on-call commander rota. Hands over out loud when changed. |
| Communications lead | Writes and posts status updates on the tier's interval, answers stakeholders, keeps people out of the technical channel. | Someone who knows the customers and is not debugging. |
| Technical lead | Runs the diagnosis and the fix, proposes changes to the commander, pulls in experts. | The engineer who knows the failing system best. |
| Scribe | Keeps the UTC timeline: findings, decisions, every change and who made it. | Any responder who is not in the critical path. |

On a small team one person may hold 2 roles, but never commander and
technical lead together during a SEV1.

## Workflow: 5 phases in order

1. **Declare.** Pick a tier, name the commander, open the room, post the first
   update.
2. **Assess.** Agree on the confirmed impact: who is affected, since when,
   what is broken. Keep hypotheses in a separate list.
3. **Mitigate.** Get users working again before you hunt for the root cause.
   - The commander approves each production change before it runs.
   - The scribe logs each change with time, author and purpose.
   - If a change makes things worse, roll it back.
   - Save evidence and redacted logs first when that is possible.
4. **Resolve.** Confirm recovery with real signals, not with one test. If
   security was involved, confirm containment too. Only then close.
5. **Follow up.** Schedule the review (see `post-incident-review.md`), file
   action items, thank the responders.

## Status update draft

Write it for the communications lead to post. Keep facts and guesses apart.

```markdown
**[SEV<N>] <Short title>, update <number>, <YYYY-MM-DD HH:MM> UTC**

Status: Investigating | Mitigating | Monitoring | Resolved

Confirmed impact: <who is affected, what does not work, since when in UTC>

Current hypothesis (not confirmed): <what the team thinks, or "none yet">

What we are doing: <current action>

Next update: <YYYY-MM-DD HH:MM> UTC or sooner if things change.
```

Example for a payments page that fails for all users since 2026-11-03 14:05
UTC:

- Tier: SEV1, because all users lose a revenue path.
- Ask the owner to open the room, name the 4 roles and page per the SEV1
  schedule.
- First update: status Investigating, confirmed impact "card payments fail
  for all users since 2026-11-03 14:05 UTC", next update in 15 to 30 minutes.
- Push for restoration first: a rollback of the last deploy, a feature flag,
  a failover to a healthy region, whichever the team has.
- Remind the scribe to log each change with its UTC time.
- State that you have sent nothing. The communications lead posts the update.

## Check before you hand it over

- 4 roles named, commander approves changes.
- Updates have a UTC time with the date and a next-update time.
- Confirmed impact and hypotheses are in separate lines.
