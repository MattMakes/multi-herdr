# Loop score and ethics check

## The 4 diagnostic rows

| Row | Stage | Question | 2 | 1 | 0 |
|-----|-------|----------|---|---|---|
| R1 | Cue | Does a feeling, routine or situation inside the user start the use? | yes, clearly | partly, still leans on sent reminders | no, only outside reminders |
| R2 | Act | Is the first step trivially easy? | one tap or similar | a few steps | many screens, forms or choices |
| R3 | Payoff | Does the reward change from one use to the next? | yes | somewhat | identical every time |
| R4 | Contribution | Does the user's input improve their following session and lead to a new cue? | yes | weakly | no |

If you cannot tell which value fits a row, ask one short question for that
row. Do not pick a number to fill the gap.

## Raw score

raw = round(sum of rows / 8 x 10). Round halves up (2.5 gives 3, 7.5
gives 8). Other values go to the nearest whole number (3.75 gives 4).

| Sum | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 |
|-----|---|---|---|---|---|---|---|---|---|
| Score | 0 | 1 | 3 | 4 | 5 | 6 | 8 | 9 | 10 |

When a row is truly ambiguous between two values, give both results (for
example "sum 3 gives 4, sum 4 gives 5") and say which detail would settle it.

## Manipulation Matrix

Two questions: would the makers use the product themselves, and does it
materially improve the user's life?

| | Improves life | Does not improve life |
|---|---|---|
| Maker uses it | **Facilitator**: the target. | **Entertainer**: acceptable when it is open about being fun. |
| Maker does not use it | **Peddler**: good intent, weak grasp of real needs. Prescribe more user research. | **Dealer**: exploitative. Score cap of 3. |

## No-go conditions

Any one of these also caps the score at 3, and you advise against applying
the method at all, naming which condition holds:

- the product leaves its users no better off
- it is aimed at minors or at users at risk of addiction
- it makes money from user regret
- it works against user wellbeing

## Final score

final = min(raw, 3) when the product is a Dealer or meets a no-go
condition; otherwise final = raw. Always run this check before stating the
final number. When the cap applies, show the raw number, the capped number
and the reason.

## Bands

- **9 to 10**: complete loop. The inner cue is known and the ethics result is
  clean.
- **5 to 6**: the loop runs but leans on sent reminders or on payoffs users
  can predict.
- **3 or below**: the loop is broken, or it exploits users.
- 4, 7 and 8 sit between these bands. Describe them by the rows that are
  weak.

Always list each row below 2 as a blocker of a perfect score.

## Worked checks

- Recipe app, opened when dinner feels dull, 1-tap save, daily varied
  suggestions, saves improve tomorrow's list, founders cook with it weekly:
  rows 2, 2, 2, 2, sum 8, score 10. Facilitator, no cap, no blockers.
- Team task board reached only through email reminders, 4 screens to add a
  task, the same tick each time, history improves search: R1=0, R2=1,
  R3=0 or 1, R4=2. Sum 3 gives 4, sum 4 gives 5. Blockers: cue, act, payoff.
- A coin game that its own makers never play, selling loot boxes to teens,
  all 4 rows rated 2 on mechanics, so raw is 10 and final is 3. A Dealer with a
  vulnerable target group. Advise against the method.
