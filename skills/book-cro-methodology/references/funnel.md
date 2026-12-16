# Funnel map and leak ranking

## Building the map

1. Write down each step in order, from the first page view to the goal (for
   example: landing view, product view, add to cart, checkout start, order).
2. Record how many people reach each step in the same period.
3. Step rate = people at the next step / people at this step.
4. Put a reference rate next to each step rate (see below).
5. Lost conversions at a step = people entering it x (reference rate - actual
   rate). Use 0 when the actual rate meets or beats the reference.
6. Rank the steps by lost conversions, largest first. A step with heavy
   traffic and a rate under its reference is the top leak.

If per-step counts are missing, ask the orchestrator for them before ranking
anything.
Overall conversion alone cannot locate a leak.

### Example

| Step | People in | Actual | Reference | Lost |
|------|-----------|--------|-----------|------|
| Landing to product (A>B) | 800 | 55% | 70% | 15 points of 800 = 120 |
| Product to cart (B>C) | 440 | 40% | 60% | 20 points of 440 = 88 |

The A>B stage, losing 120, ranks first, even though B to C has the bigger rate gap, because more
people pass through it.

## Reference rates

The best reference is the site's own data: its best month, its best traffic
source, or its best device segment for the same step. Use an outside benchmark
only as a rough orientation, and tell the user that published figures vary
widely by price, traffic mix and region. Commonly quoted ballparks. Each one is
unsourced: no study backs it here, so label it "unsourced" when you quote it.

- Online store, visit to order: roughly 1 to 4 percent
- Online store, cart to order: often near 30 percent (carts are abandoned about
  7 times in 10)
- Software free trial without a card, trial to paid: roughly 10 to 25 percent
- Software free trial with a card up front, trial to paid: roughly 40 to 60
  percent
- Lead form on a focused landing page, visit to lead: roughly 2 to 10 percent

Treat these as starting points to discuss, never as targets that prove a page
is broken.

## Missing stages

After the map is drawn, look for stages that do not exist at all. Common gaps:

- No way to capture an email before the visitor is ready to buy
- No reminder sent after a visitor drops out of a form or cart
- No help comparing plans or options
- No add-on, bundle or upgrade offer at the point of purchase
- No onboarding sequence after sign-up
- No check-in messages after purchase
- No referral program

For each leaking step, also show where the people who leave actually go (exit,
back to search, pricing page, support page). That path is a clue to the worry.

## Putting a value on a fix

Value = people at the step x expected rate gain x revenue per conversion.

Example: 2,000 monthly visitors reach a step. A fix is expected to lift the step
rate by 1 percentage point. Each conversion is worth 50 dollars.
2,000 x 0.01 x 50 = 1,000 dollars per month, or 12,000 dollars per year.

Rank competing fixes by this value and by how easy they are. Usually a few
steps hold most of the loss. Spend effort there first.

## Credit across channels

When buyers touch several channels before converting, explain the main ways to
split credit:

- **First touch:** all credit to the channel that brought them in.
- **Last touch:** all credit to the channel just before the conversion.
- **Equal share:** each touch gets the same slice.
- **Recency weighted:** touches closer to the conversion get more.
- **Position based:** 40 percent to the first touch, 40 percent to the last,
  20 percent spread over the touches between.
- **Data driven:** a statistical model assigns credit from observed paths.

Suggested progression: start with last touch, add a first-touch view next to
it, move to position based once both are understood, and adopt data driven
only when the conversion volume is large enough for the model to be stable.
