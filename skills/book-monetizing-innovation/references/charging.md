# Charging model, price changes and launch checkpoints

## Step 1: choose the price metric

A good metric passes all 5 tests:

1. It grows as the customer gets more value.
2. The customer can predict their bill.
3. Buyers see it as fair.
4. Both seller and buyer can measure it.
5. It does not punish behavior the seller wants, such as more use or more
   collaborators.

Endorse only a metric that passes all 5. Otherwise list each failed or
untested one as open and withhold the endorsement.

## Step 2: match the model to how value builds up

| Value builds up | Model |
| --- | --- |
| Steadily over time | Subscription |
| With each unit consumed | Usage-based |
| As separate, countable results | Outcome-based |
| In a mix of these | Base fee plus usage |

Freemium and free trials are acquisition tools on top of a model. Use the
free tier rules in `packaging.md`. Dynamic pricing is allowed only when
it never varies by a protected personal characteristic and never exploits
locked-in customers.

## Step 3: name failure modes and safeguards

- **Subscription:** paying for idle seats, churn at renewal. Safeguards:
  usage reviews, right-size offers, value reports.
- **Usage-based:** bill shock, unpredictable revenue. Safeguards: alerts
  when spend nears a set level, hard caps, a public table of volume
  discounts, and an opt-in contract for buyers who commit to a volume.
- **Outcome-based:** disputes over attribution, slow cash. Safeguards: an
  agreed measurement, a baseline, a minimum fee.
- **Base plus usage:** a confusing bill. Safeguards: a clear included
  allowance and 1 overage rate.

Example: a messaging API whose customers send from hundreds to millions of
messages a month. Pick a per-message metric. Recommend pure usage pricing,
or a base fee with usage on top. Insist on all 4 usage safeguards above.

Give the recommendation with its reasons and its risks.

## Price increase or model change

1. Re-run recent billing history under the new terms. Find who pays more
   and by how much.
2. Open the announcement with the value delivered, before any number.
3. Give long notice, plus a period in which old terms stay protected.
4. Put new customers on the new terms first.
5. Offer each affected account a one-time choice, for example stay on the
   legacy plan for a set period or move now with a benefit.
6. Track results per cohort, not as 1 average.

Never use the change to strand a customer's data or to squeeze a customer
who cannot leave.

## Launch checkpoints

Before launch, agree on 3 review dates: roughly day 30, day 60 and day
90. For each one,
write down the metric, the threshold and the action planned if the
threshold is missed.

When early results disappoint, check awareness, channel and packaging
first. Cut price only after those are ruled out.
