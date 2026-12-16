# Focus metric, guard metric and target

## Choosing the focus metric

1. Look up the candidate for the model and stage pair (table below).
2. Replace the generic core action with the action where this user really
   gets value. A login or an app open is almost never that action.
3. Run the candidate through the 4 audit checks.
4. Pick its guard (next section).
5. Write the target (section after that).

Only one focus metric applies to the company at any moment. If a team within it keeps its own,
that team also has only 1.

| Stage | Candidate focus metric |
|---|---|
| Problem validation, any model | How many interviewees confirm the pain, how often it happens, and that they would pay |
| Repeat use, online store | 90-day repeat purchase share of new buyers |
| Repeat use, subscription software | Share of each cohort still doing the core action in month 3 |
| Repeat use, free app | Day-30 retention of each install cohort |
| Repeat use, content site | Share of visitors who return within 30 days |
| Repeat use, community | Share of new members who post or comment within 30 days |
| Repeat use, marketplace | Share of listings that close a deal within the window |
| Referral, any model | Referral factor and cycle time |
| Unit economics, any model | Lifetime value to acquisition cost, or months to recover acquisition cost |
| Expansion, any model | Unit economics per channel plus operating health |

Treat the middle rows as first drafts. Fit each one to the point where the user
actually receives value.

## Choosing the guard metric

Ask: how could the team hit the focus number while doing damage to the
business? The guard is the number that would show that damage.

| Focus metric | Guard metric |
|---|---|
| Growth in new signups | Share of each new cohort still active after 30 days |
| Speed of closing sales | Refund rate |
| Revenue from email | Unsubscribe rate and complaint rate |
| Acquisition cost | Lifetime value for each channel |
| Retention of existing cohorts | Weekly new trials or signups |

## Writing the target

Fix all 4 parts before the work begins:

1. A number.
2. A date.
3. What the team does if it hits the number.
4. What the team does if it misses.

If the date or the miss response is missing, call the target incomplete.

Where the number comes from:

- The baseline the team measured itself.
- A published benchmark, only as a first guess (see `benchmarks.md`).
- The level the business must reach to pass the next stage.

When the 3 sources point at different numbers, the business requirement
decides. Pick a date far enough out for 2 or 3 experiment rounds.

Template:

> By <date>, <focus metric> reaches <number>, while <guard metric> stays
> within <limit>. On a hit: <action>. On a miss: <action>.

Never hand the focus metric to a single staff member as a personal quota.
It is a team number.

## Changing the focus metric

Accept a change when 1 of these holds:

- The target was met and stayed met across several cohorts.
- The company pivoted.
- The number has stopped moving and a different constraint is now plain.
- Several reviews in a row ended with no decision based on it.

Refuse a change when the real reason is that the value looks bad and the
deadline is near. Tell the user to carry out the miss response that was
agreed at the start. If none was written, ask them to write it now and then
follow it.

Expect a normal change of focus roughly once every 1 to 3 quarters. This
interval is an unsourced rule of thumb.

Example: the team tracks retention on day 7 and aims for 30 percent by
April 1. On March 20 it stands at 17 percent, and the team wants to track
daily actives instead. Refuse the switch: the only reason is a poor value
close to the deadline. Point to the agreed miss response, or have the team
write one today.
