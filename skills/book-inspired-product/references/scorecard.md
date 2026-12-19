# Scorecard: 7 rows, 1 point each

Use this when the user explains how their team or company works and wants
to know where it stands.

## Rows and fixes

| # | Row (answer yes or no) | Fix when the answer is no |
| --- | --- | --- |
| 1 | The PM lists the top 3 customer problems, learned through direct customer contact | The PM talks directly with customers every week |
| 2 | Ideas are tried with real users before the build starts | Test each significant idea's riskiest claim with target users before the build |
| 3 | Engineers take part in discovery | Bring engineers into interviews and prototype sessions |
| 4 | The team is judged by outcome metrics rather than by shipped features | Swap the feature roadmap for OKRs that state outcomes |
| 5 | Team members can describe the vision and the strategy | Write a vision and a strategy for the quarter, and repeat them often |
| 6 | Stakeholders bring problems, not solutions | Coach stakeholders, and pre-sell work with opportunity assessments |
| 7 | Validated increments reach users every 2 weeks or more often | Cut work into smaller increments, and fund continuous integration plus feature flags |

## Bands

- **6 or 7, with yes on rows 3, 4 and 6**: teams own outcomes. Discovery runs
  all the time, and engineers are in it.
- **4 or 5, or 6 with a no on row 3, 4 or 6**: partial. Discovery happens but
  not on a regular rhythm, or teams answer only in part for outcomes.
- **3 or lower**: feature factory. Teams receive lists of features with dates
  and do no discovery.

If an unknown row could change the band, call it provisional and give the
possible range.

## How to report

1. Go through the rows in order. For each row, say yes, no or unknown, and
   quote the fact from the user that decides it.
2. A row the user gave no facts for is `unknown`. Ask 1 short question about
   it, or say plainly that an unknown row earns no point.
3. State the score as `N of 7` and the band.
4. List every failed row with its fix. Fit the fix to the user's facts: name
   their customers, their stakeholders and their release rhythm.
5. Say what reaching 7 of 7 would take, starting with the row that is
   cheapest to fix.

## Worked check (invented)

Input: a dental booking app with a team of 6. Each quarter, the COO sends
the team a dated feature list. Nobody talks to patients. Engineers see only
tickets. Releases go out once a month.

| Row | Result | Reason |
| --- | --- | --- |
| 1 PM customer contact | no | Nobody talks to patients |
| 2 Test before build | no | Features arrive with dates and go straight to build |
| 3 Engineers in discovery | no | Engineers see only tickets |
| 4 Outcome measurement | no | The team delivers a dated feature list |
| 5 Vision and strategy | unknown | Not described, so no point; ask the user |
| 6 Stakeholders bring problems | no | The COO hands over features |
| 7 Release every 2 weeks or less | no | Releases are monthly |

Score: 0 of 7 (1 of 7 at most if row 5 turns out to be yes). Band: feature
factory (3 or lower). Fixes, fitted to this team:

- Row 1: the PM books short calls with patients and clinic front-desk staff
  every week.
- Row 2: before the next feature on the COO's list is built, 5 patients try
  a clickable prototype of it.
- Row 3: 1 engineer joins each patient call and each prototype session.
- Row 4: turn the COO's list into outcomes, for example the share of
  bookings finished without a phone call, with a start value and a target.
- Row 6: bring the COO an opportunity assessment for the top item, and ask
  what patient problem it is meant to solve.
- Row 7: split work into pieces that ship in 2 weeks or less, behind feature
  flags.
