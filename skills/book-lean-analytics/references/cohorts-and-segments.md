# Cohorts, segments and correlation

## Reading a cohort table

1. Group users by the week or the month in which they signed up.
2. Call a user retained in a period only if they did the core value action
   in it. A visit or a login is not enough.
3. Build a grid: 1 row per cohort, 1 column per period since signup.
4. Read down a column to compare cohorts at the same age. Better numbers
   in recent rows can come from a new acquisition mix, so compare like
   segments before you credit the product.
5. Follow each row from left to right and check if the curve levels off. A level tail is a
   base of users who stay. A curve that keeps falling to zero is not.

Warnings:

- Give each ratio its user count and an interval. When the interval is wider
  than the difference you care about, say so and ask for a wider grouping or
  a longer window.
- The current period is unfinished. Leave it out or mark it partial.
- When the definition of retained changes, recompute every past cell, or
  the rows stop being comparable.

## Splitting an aggregate

Before you explain why a total looks flat, rising or falling, split it by:

- device
- region
- acquisition channel
- use case
- price tier

Treat a gap between segments as strategic only when it is larger than its
uncertainty and large enough to change a decision. Set a minimum segment size first, and call smaller segments noise.

Warn that a shift in the mix of users can push the total in 1 direction
while every segment moves in the other. Example: each segment converts
better, but more traffic now comes from the weakest segment, so the overall
rate falls.

## Correlation is not a lever

When a behavior goes together with a good outcome, give 2 readings:

1. The behavior creates the outcome.
2. Users who already intend to stay do both the behavior and the outcome.

Advise a randomized test that changes only 1 thing. Before it starts, fix
the success metric, the smallest effect worth acting on, the sample size and
the end date. Report the effect with its interval, and how many users in
each group did the behavior. Only when the interval rules out the smallest
effect worth acting on, and the groups differed in behavior, treat the
behavior as a sign of intent and keep looking for the real value moment.

Example: day-1 calendar linkers show 4x the retention of other users, and the
team wants to make calendar linking mandatory. State both readings. Advise
a randomized test where 1 group gets the mandatory step and 1 group does
not, with the success measure and the rest fixed in advance. If the step
raised linking and the interval rules out a retention gain worth having,
calendar linking was a marker of intent, not a cause. A wide interval
settles nothing.
