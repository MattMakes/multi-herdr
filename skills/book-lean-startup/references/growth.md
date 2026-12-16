# Growth models

Get a single model working well before a second one starts. When a user plans to
run several together, recommend choosing just 1. Effort split across models makes it hard to
tell which change caused which result.

## Retention growth

Growth rate = rate of new customers - rate of lost customers, both over the
same window and base.

Tune it by cutting churn first. A product that keeps customers grows even
with modest acquisition. Watch cohort return rates (`measures.md`).

## Referral growth

Referral factor = (share of users who invite) x (invites per inviter) x
(share of invitees who join).

Measure all 3 on one cohort over one window. Count each referred sign-up once,
and only those who would not have joined anyway.

- Above 1.0: each user brings more than 1 new user, so growth feeds itself.
- At or below 1.0: referrals add users but do not sustain growth alone.

Example: 1 user in 10 sends invites, an inviter sends 5 of them, and 3 invitees in 10 sign up.
0.10 x 5 x 0.30 = 0.15. Because 0.15 is below 1.0, the referral loop cannot
sustain itself. Raise the invite share, make invites easier to send, or
improve the invitee landing step.

## Paid growth

Ratio = lifetime value / acquisition cost. Target: above 3, an unsourced
rule of thumb. Lifetime value is contribution margin, not revenue, for the same
cohort as the cost. Also check payback: the months of margin that repay the
cost must fit within the cash left.

Example: acquisition cost 80 dollars, lifetime value 200 dollars.
200 / 80 = 2.5, which falls short of 3. Increase lifetime value
(price, retention, upsell) or lower acquisition cost (cheaper channels,
better conversion), then recheck before raising ad spend.

## Picking a model

- Customers return often and churn is low: retention.
- The product is better with more users or is shared by nature: referral.
- Each customer is worth a lot and channels are measurable: paid.

Show the arithmetic in every answer that gives numbers.
