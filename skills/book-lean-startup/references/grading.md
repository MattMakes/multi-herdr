# Grading rubric

## The 5 checks

| Check | 0 points | 1 point | 2 points |
|---|---|---|---|
| C1 Riskiest bet | No bet is named, or only safe ones | The worst bet is named | The worst bet is named and its rank rests on rung 3+ evidence |
| C2 Test | No test of that bet | A test is described | The test produced, or its design rests on, rung 3+ evidence about that bet |
| C3 Deciding measure | No number, or only vanity totals | A number that could confirm or kill the bet | That number has a baseline from real customer actions |
| C4 Smaller test | The team never asked if less work would do | A cheaper or smaller test was weighed | A smaller test ran and produced rung 3+ data |
| C5 Failure plan | Nothing says what a bad result means | A rule for a bad result exists | The rule has a threshold set before the build, tied to rung 3+ data |

Evidence rungs (from `SKILL.md`): 1 belief, 2 words, 3 early-access
sign-up, 4 deposit, 5 ongoing use. Statements alone are rung 2 and never
earn the second point, even when the test ran. Evidence must match the claim:
a price claim needs paid behavior.

## Weakest check

The weakest check is the one with the fewest points. On a tie, use the
order C2, C1, C3, C4, C5. Without a test of the riskiest bet the team
learns nothing, so C2 goes first. When C1 is also 0, say that the test
needs the bet to be named first. Name exactly 1.

## Bands

- 9 to 10: ranked bets, a real experiment on the worst one, decision-grade
  numbers, and change rules written before building.
- 7 to 8: close to the top band. Name the missing piece.
- 5 to 6: some experiment, but vanity numbers or no change rules.
- 4: between the low and middle bands. Name what lifts it.
- 0 to 3: build-it-all-first, trust in opinions, or spending ahead of proof.

## Worked example

Input: an 8-month build of a full boat-rental booking platform, then a
launch, tracked by total installs.

- C1: 0. No bet is named. The plan assumes boat owners and renters will
  both come.
- C2: 0. Nothing is tested before launch.
- C3: 0. Total installs is only a vanity total, so the rubric row above
  gives 0 points.
- C4: 0. No smaller test was considered.
- C5: 0. Nothing says what happens if few people book.

Total: 0/10, in the 0 to 3 band. The weakest check is C2: the plan never tests the
bet with the highest danger. Because C1 also scores 0, naming that bet comes first.

Advice:

- Name the riskiest bet, likely "renters will book and pay through us".
- Before building, book rentals by hand for a few weeks (concierge), with the
  terms stated and a real deposit or payment. A request form shows interest only.
- Swap the install total for the count of active users divided by installs, and for the share
  of visitors who complete a paid booking.
- Write the failure rule now, for example "if fewer than 5 percent of
  visitors pay for a booking in 4 weeks, we change the offer".
