# The 7-question diagnostic

## Questions and fixes

| # | Question | Fix when the answer is not yes |
| --- | --- | --- |
| Q1 | Could the persistence layer be swapped with no edit to the business rules? | Hide persistence behind an interface that the rules call. |
| Q2 | Does at least 1 narrow path run end to end through every layer today? | Get 1 thin end-to-end slice working before adding breadth. |
| Q3 | Is every business rule stated in exactly 1 place? | Choose the single authoritative definition and delete the other copies. |
| Q4 | Would someone new to the code call it tidy? | Reserve scheduled time for repair work (see `decay.md`). |
| Q5 | Do estimates come as ranges, with a numeric confidence only where past coverage backs it? | Move to range or three-point estimates (see `estimation.md`). |
| Q6 | Can a release be undone within the service's recovery objective, with a verified rollback that keeps the data? | Set a recovery objective for the service, add runtime feature switches and a release method that runs old and new environments side by side, and test that rollback loses no data. |
| Q7 | Does the person pick up a new skill or idea every week? | Book weekly learning time and track that it happens (see `learning.md`). |

Answer each with yes, no or unknown. An unknown scores as no. For each unknown, name the fact that would turn it into yes or no.

## Score

Score = yes count x 10 / 7, rounded to a whole number.

| Yes count | Score |
| --- | --- |
| 0 | 0 |
| 1 | 1 |
| 2 | 3 |
| 3 | 4 |
| 4 | 6 |
| 5 | 7 |
| 6 | 9 |
| 7 | 10 |

## Bands

| Score | Band |
| --- | --- |
| 8 to 10 | Sound. A 10 means every principle holds. A 9 means 1 question did not get yes. |
| 4 to 7 | Strained. 1 or 2 violations make change measurably costly. |
| 0 to 3 | Eroded. Copies of the same knowledge are spread around, mutable global state is shared, or decay has built up. |

Scores 9, 10, 5, 6 and 0 to 3 are the anchor points. The other scores take the closest anchor: 8 goes to Sound, 7 goes to Strained. 4 is equally close to 3 and 5, and this skill puts it in Strained.

## Report

1. Score and band.
2. Each question that did not get yes, with its fix from the table.
3. For each unknown, the missing fact.

## Worked example

Input, a ticketing service:

- Database queries sit directly inside the request handlers.
- Nothing works end to end yet.
- Each rule has 1 definition.
- The code reads cleanly.
- Every estimate is a range.
- Reverting a release meets the service's recovery objective, and a rollback test lost no data.
- The owner studies something new every week.

- Q1 no: queries sit inside the handlers, so a storage change touches the rules.
- Q2 no: no path runs end to end.
- Q3 to Q7 yes.

5 yes answers: 5 x 10 / 7 = 7.14, so the score is 7, band Strained.

Failed:
- Q1. Fix: hide persistence behind an interface that the rules call.
- Q2. Fix: get 1 thin end-to-end slice working before adding breadth.
