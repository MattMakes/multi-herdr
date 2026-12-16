# On-call rotation

Everything below is **example policy**. Label it so in the draft.

## Rotation

- Primary: rotates every week. Needs at least 5 people so that nobody is on
  call too often.
- Secondary: a separate rota, shifted from the primary so that the same pair
  is not always together. When the secondary is paged depends on the tier:
  see the paging timeline below.
- Response expectations: acknowledge a page in 5 minutes, be at a laptop and
  online within 15 minutes.
- Handoff: the outgoing primary writes a short note of open issues, recent
  changes and anything flaky, and the incoming primary reads it.

## Health limits

- No more than 2 weeks in a row on call.
- At least 2 weeks off between turns.
- A night with 4 hours or more of incident work earns a late start on the
  next day.
- Track pages per shift. A rising count is a signal to fix noisy alerts.

## Notification policy

Who is paged, and at which elapsed time, follows the 1 paging timeline per
tier in `severity-and-escalation.md`. Copy that table into the draft. Do not
write a second timeline here.

How each person is reached:

- **High urgency** (SEV1, SEV2): an app push first, a voice call 1 minute
  later, and an SMS at the 2 minute mark.
- **Low urgency** (SEV3 and below): push notification, then email after 5
  minutes.

Use generic tool names in drafts ("the paging tool", "the team chat") unless
the user names their own products.

## Check before you hand it over

- At least 5 people on the primary rota.
- The paging timeline is the one per tier from `severity-and-escalation.md`.
- Health limits are present.
- Numbers are marked as example policy.
