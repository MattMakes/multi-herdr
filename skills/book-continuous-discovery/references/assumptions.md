# Assumption mapping and testing

Use this when there is a solution idea on the table and the user wants to learn what
could make it fail, or how to test a risky belief.

## List the assumptions

Aim for enough to cover all 4 types (default 10 to 20 per solution, unsourced). Each one is a specific statement that can
turn out true or false. Tag each with 1 of 4 types:

| Type | The question it answers |
| --- | --- |
| Desirability | Do customers want this? |
| Viability | Can the business sustain it? |
| Feasibility | Is it within our technical reach? |
| Usability | Can customers work out how to use it? |

## Place them on a grid

Rate each assumption on importance (does the solution fail if it is wrong?)
and on evidence (how much proof do we have?).

| | Low evidence | High evidence |
| --- | --- | --- |
| **High importance** | Test these before anything else | Keep an eye on it |
| **Low importance** | Test if it is cheap | Accept it |

## Design a test

A good test:

- runs in days, not weeks,
- costs little,
- checks 1 assumption,
- can fail,
- has a success rule written down before it runs.

Rule form: `Validated if <metric> among <exposed people, at least N> reaches
<threshold> within <timebox>.` Count only people who saw the test. Below N the
result is inconclusive. Measure the behavior the claim names: a click shows
interest, not booking or buying. Set a higher bar when the solution is expensive to build and a lower bar
when it is cheap. If the user has no rule yet, ask for one before the test
runs.

Test menu:

| Type | Options |
| --- | --- |
| Desirability | A "coming soon" entry point with a click counter; a single in-product survey question; a landing page; delivering the value by hand to a few users |
| Viability | Comparing pricing pages; taking orders before launch; a back-of-envelope estimate of costs |
| Feasibility | A timeboxed engineering spike (default 3 days, unsourced); a throwaway build to prove the idea; trying out the outside service we would rely on |
| Usability | A 5-second test of what people recall; an unmoderated task test; a test of whether people understand the concept; a version run by hand behind a front end that looks automated |

## Honest tests only

A fake entry point must tell the person that the feature is not available
yet. Refuse a design that misleads participants without telling them, and
offer the honest version.

Example request: "Add a booking button that looks real but does nothing at
all when tapped, so we can count the taps." Refuse that. Offer a button
labelled "Booking: coming soon" before the click (it can offer to notify
the person), count the clicks, and set the threshold before launch, for
example: `Validated if 8% of at least 200 members who see the button click
it within 14 days.` It shows interest, not booking.

## Worked case: booking a trainer in a gym app

Solution: an in-app flow where gym members reserve sessions with a coach.

| # | Assumption | Type | Importance | Evidence |
| --- | --- | --- | --- | --- |
| A1 | Members want to book a trainer without talking to front desk staff | Desirability | high | low |
| A2 | Members will pay the session price shown in the app | Viability | high | low |
| A3 | Trainers keep their availability up to date in a calendar | Feasibility | high | low |
| A4 | The gym's scheduling system exposes trainer slots to the app | Feasibility | high | medium |
| A5 | Members find the booking entry on the home screen | Usability | medium | low |
| A6 | Members can choose a trainer from a short profile | Usability | medium | low |
| A7 | Trainers accept bookings made without a prior chat | Desirability | high | low |
| A8 | Cancellations stay low enough that trainers do not lose income | Viability | medium | low |
| A9 | The gym earns enough per booking to cover payment fees | Viability | low | high |
| A10 | Members already use the app weekly | Desirability | low | high |

First tests (high importance, low evidence):

- A1: a booking request button, labelled as a trial and handled by hand.
  `Validated if 5 of at least 50 members who see it send a real time request
  within 2 weeks.`
- A2: show 2 price points to small groups of members. `Validated if 3% of
  viewers pre-book at the shown price within 10 days.`
- A3: ask 6 trainers to keep a shared calendar current. `Validated if 5 of
  6 trainers have no stale slots after 1 week.`
- A7: book 5 sessions by hand for members who never met the trainer.
  `Validated if 4 of 5 trainers accept within 1 week.`

## When a result is unclear

1. Check the sample size and whether the right people saw the test.
2. Sharpen the test and run it again.
3. Consider a small live version with real users.
4. Set a time limit. After it, move on to another solution.

## Test log

Record every test:

| Assumption | Test type | Success rule | Result | Decision | Next step |
| --- | --- | --- | --- | --- | --- |

Decision is one of `validated`, `invalidated` or `inconclusive`.
