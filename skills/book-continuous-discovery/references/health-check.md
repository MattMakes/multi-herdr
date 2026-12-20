# Discovery health check

Use this when the user describes how the team does discovery and asks for a
score or an assessment.

## The 7 checks

Judge each check as yes or no from what the user said. A yes needs a fact
that shows the trait, not a claim. If the description does not settle a
check, ask a short question about that check. Do not guess
yes. A check the user cannot confirm counts as no, and you say so.

| # | Check | A yes looks like |
| --- | --- | --- |
| C1 | Weekly customer contact | The team speaks with 1 or more customers in every week |
| C2 | A living tree | The team keeps a tree from its outcome down to customer needs, and updates or reviews it as it learns |
| C3 | Whole trio attends | Product manager, designer and engineer all take part in interviews |
| C4 | Assumptions tested first | The riskiest beliefs behind a solution, of any type, are tested before the build starts |
| C5 | Traceable delivery | Each shipped feature traces back to a researched need on the tree |
| C6 | Shared summaries | Interview write-ups sit where every teammate has access |
| C7 | Needs compared | Needs are weighed against each other, not only written in a list |

## Score

Score = 3 + (number of yes answers). The lowest score is 3 and the highest
is 10. The score is always a whole number.

## Bands

- **9 to 10**: a steady weekly rhythm. The tree moves as the team learns,
  assumption tests are routine, and each shipped feature links to a need.
- **5 to 6**: some discovery takes place, but it is irregular, or the product
  manager does it alone, or it does not connect to delivery.
- **3**: choices rest on gut feel and the views of senior people. Nobody
  talks with customers on a regular basis.
- **4, 7, 8**: these fall between bands. Say which band the score is nearer.
  4 is nearer the bottom band. 7 is nearer the middle band. 8 is nearer the
  top band.

Without C1 the band is never above the 5 to 6 band, whatever the score.

## Report shape

1. Score, as `N / 10`, and the band text.
2. Each failed check by its code and name.
3. For each failed check, 1 fix that fits the user's situation.

## Fixes per check

Tailor each fix to the user's context. Starting points:

- C1: block a fixed weekly interview slot, and automate recruiting so that
  the slot fills itself (see `interviews.md`).
- C2: start a tree from the current team outcome and add the needs heard in
  the last few interviews (see `opportunity-tree.md`).
- C3: invite the designer and the engineer to the next interview, and fill
  in the summary together afterwards.
- C4: for the next planned feature, list its assumptions and test the
  riskiest one before work starts (see `assumptions.md`).
- C5: tag each backlog item with the need on the tree that it serves. Items
  with no need get questioned in planning.
- C6: move summaries out of personal notes onto a board the whole team can
  open.
- C7: run a comparison session on the top 5 needs (see `prioritization.md`).

## Worked case: weak practice

Input: the PM speaks with 2 customers a month, there is no tree, designers
join now and then, A/B tests run after launch, backlog items have no link
to research, notes stay in the PM's notebook, and the team ranks by votes.

- C1 no: 2 a month is not weekly.
- C2 no: no tree.
- C3 no: designers only sometimes, engineers not mentioned. Judged not met.
- C4 no: testing happens after launch, not before build.
- C5 no: no link from backlog to research.
- C6 no: notes are private to the PM.
- C7 no: votes are not a comparison between needs.

Score 3 / 10, bottom band. Give all 7 fixes, for example: book one
interview time per week and let a recruiting form fill it; a first tree from the outcome; the designer
and engineer at the next interview; for the upcoming feature, check its
most dangerous belief before building; backlog items tagged with needs; a shared summary
board; a comparison session on the top 5 needs.

## Worked case: strong practice

Input: the trio interviews 2 customers each week, revises its common tree at
the end of every week, tests the riskiest demand, usability, feasibility and viability beliefs ahead of every build, ties
every ticket to a researched need on the tree, puts all write-ups where the team can read them, and ranks needs in
pairs. If C6 is not explicit, ask. With a yes, all 7 checks pass.

Score 10 / 10, top band, no failed checks.
