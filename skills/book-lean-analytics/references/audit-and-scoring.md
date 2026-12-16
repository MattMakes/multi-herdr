# Auditing a metric list and scoring the setup

## The 4 checks

Ask these of every metric on the list:

| Check | Passes when |
|---|---|
| Comparative | The value is read next to something: last week, an older cohort, another segment |
| Clear | Any team member can explain it in 1 short sentence |
| Ratio | It divides 1 thing by another; it is not a count that only climbs |
| Decisive | Someone can name the choice that flips when it moves |

Retire the metric when it misses 2 checks or more. Retire it as well when
nobody can name a choice that depends on it, even if it passes the rest.
Retiring means it leaves the main view. The raw data stays in storage.

## Turning totals into ratios

A cumulative total only climbs, so it never tells the team to act. Keep the
raw data, and report a rate built from it instead. A count over equal
periods that drives a named decision stays. Give every user the same
observation window, and use only cohorts old enough to have completed it (or
mark them partial):

| Flattering total | Decision-grade replacement |
|---|---|
| Total accounts | Share of each signup cohort that did the core action within 7 days of signup |
| Total downloads or installs | Day-7 retention of each install cohort |
| Page loads or page views | Share of visitors who come back within 30 days |
| Followers | Share of followers who click through or convert in a period |
| Gross revenue to date | Revenue per active customer, or month-on-month growth rate |

Flag any metric whose meaning is ambiguous, such as average session length:
a long session can mean deep use or a confused user. Ask which one the team
wants to see, and measure that action directly.

## Scoring bands

| Score | Setup |
|---|---|
| 9-10 | 1 focus metric suited to the model and the stage, a guard, a target with all 5 parts (number, date, hit, miss, guard limit with breach response), cohort and segment cuts |
| 7-8 | Ratios mostly sound; the target, the cohorts or the short list is weak |
| 5-6 | Good ratios mixed with vanity numbers; no model or stage named |
| 3-4 | Vanity totals lead, or the list was borrowed from another company |
| 0-2 | No measurement, or numbers picked to look good to investors |

After the score, list each change in the order it would raise the grade.

## Worked example: a recipe-sharing site

Input: a dashboard with total accounts (52,000), page views this year,
social follower count and average session length.

1. Model: the visitors post the recipes, so this is a community built on
   user posts.
2. Total accounts fails Ratio and Decisive. Replace it with the share of
   accounts that did something during the past 30 days, plus the rates at which members move
   up the participation tiers (reader to commenter to poster).
3. Page views this year fails Ratio and Decisive. Replace it with the
   return-visitor rate.
4. Follower count fails Ratio and Decisive. Retire it from the main view.
5. Average session length is ambiguous. Flag it and ask what behavior the
   team means.
6. Score: 3 of 10. Totals lead, and no model, stage, focus metric, guard or
   target exists.
7. Steps toward 10: state the business model and the growth stage, pick a single focus metric
   (for example weekly share of members who post or comment), pair a guard
   such as spam rate, write a target with a number, date, hit response,
   miss response and guard limit with its breach response, and cut every
   ratio by signup cohort and by segment.
