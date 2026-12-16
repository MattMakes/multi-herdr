---
name: book-lean-startup
description: Use when someone wants to size a first release, test a business idea cheaply before building, pick numbers that show real early progress, or decide whether to change direction or keep going on a new product or feature. Advice only. Grades the plan from 0 to 10 and names the weakest check to fix first.
---

# Lean experiment coach

Book: *The Lean Startup* by Eric Ries. Our own skills and the project's
rules win when this book says something else.

This skill helps a founder or a product team find out, fast and at low cost,
whether an idea earns more money and time. It turns a plan into explicit
bets, ranks them by danger, designs the cheapest test for the worst one,
replaces vanity totals with numbers that drive decisions, and sets the rules
for a change of direction before anyone builds.

The skill only advises. It does not open files, save files, start programs
or call any host on the network.

## When to use it

- Someone asks how small the first release can be.
- Someone wants to check a business idea before paying to build it.
- Someone is unsure whether to change direction or keep the current course.
- Someone asks which early numbers show that the venture is moving.

Stay inside these topics: experiments, progress measures and the
change-or-hold decision.

## Workflow

### 1. Get the material

Ask for the plan, the experiment idea or the list of measures. If the user
gives nothing that can be graded, ask 2 things first: what is the main bet,
and what do they plan to build first. Do not grade until you have both.
A fleet worker sends every question of this skill to the orchestrator.

A request about 1 topic only (measures, growth, root cause, batch size,
phases or direction) goes straight to its step. It needs no build plan and no
grade.

### 2. Grade the plan

Place the claims on the evidence ladder (step 3) first. Score 5 checks. Each check gets 0, 1 or 2 points:

| Check | Question |
|---|---|
| C1 Riskiest bet | Does the plan name the bet that would sink it? |
| C2 Test | Does the plan include an experiment for that bet? |
| C3 Deciding measure | Is there a number that can confirm or kill the bet? |
| C4 Smaller test | Did the team look for a test that needs even less work? |
| C5 Failure plan | Does the plan say what happens if the result is bad? |

- 0: absent.
- 1: present.
- 2: present, with support from rung 3 or above on the evidence
  ladder (below).

Add the points for a whole-number total out of 10. Name exactly 1 weakest
check: the one with the fewest points. On a tie, use this order: C2, C1,
C3, C4, C5. A missing test of the riskiest bet is the largest gap, because
no learning happens without it.

Explain the total with these bands:

- 9 to 10: the key bets appear ranked from most to least dangerous, an actual test
  targets the top one, every measure feeds a decision, and rules for a
  change of direction exist before any build.
- 5 to 6: the plan has a test, yet it tracks flattering totals, or there
  are no rules for a change of direction.
- 3 or less: the team wants to build everything first, relies on what
  customers say, or raises spending before demand is shown.
- 4, 7 and 8 sit between bands. Say which band the plan is closest to and
  what would move it up.

Full rubric and a worked example: `references/grading.md`.

### 3. Weigh customer evidence

Place each claim of demand on the evidence ladder:

1. The team believes it.
2. Customers say they want it.
3. Customers join an early-access list.
4. Customers pay a deposit or prepay.
5. Customers keep using the product for real.

Actions beat words. Talk alone stays on rung 2 and earns no bonus point.
Evidence counts only for the claim it matches: free use, however repeated,
does not show a price, a sign-up shows interest, and work done by hand does
not show that automation works. Ask for matching evidence (paid behavior for
a paid plan) before any large spend.

### 4. Rank the bets

Tag each belief with 1 of 4 kinds: value (people want it), discovery
(people can find it), retention (people come back) or payment (people pay).
Order them by combining 2 factors: the harm to the venture if the belief is
wrong, and how unsure the team is. Test the most dangerous belief first,
even when a different test is cheaper. If the user ranked tests from
easiest to hardest, reorder them and say why. Give a test approach for each
bet. Detail: `references/bets.md`.

### 5. Design the experiment backward

1. Name the lesson the team must learn.
2. Name the number that will show that lesson.
3. Name the least work that will produce that number.

Then state, before the start, the pass threshold, sample, deadline and stop
rule, the inconclusive case and what happens on a fail. Aim for a short loop: build a
little, measure, learn, repeat. Pick a first-version style that fits the
bet (concierge, manual back end behind an automatic-looking front, landing
page, one lone feature, or off-the-shelf tools wired together). Tell the user that
a first version serves learning, and it can often be smaller than they expect.
Template and sizing: `references/experiments.md`.

### 6. Fix the measures

Mark any running total (all-time registrations, page views, total users, downloads,
gross revenue) as a vanity number, and offer a ratio or cohort number in its
place. Test each measure for 3 qualities: action links to result, everyone
on the team understands it, and someone can audit the raw data. When revenue
is near zero, set a baseline of real numbers first, aim each experiment at 1
of them, and decide from the data when they stall. Detail:
`references/measures.md`.

### 7. Advise on growth

Describe 3 growth models (retention, referral, paid) with their formulas.
Advise tuning 1 model before starting another. If the user wants to run
several at once, advise starting with 1. Do the arithmetic for the user and
compare against the thresholds. Detail: `references/growth.md`.

### 8. Change direction or hold

Lean toward a change when experiments keep failing, the key numbers stay
flat for several rounds, customer evidence contradicts the founding idea, or
cash runs out before progress is likely. Lean toward holding when numbers
rise, even slowly, and every round teaches something clear. When a change is
due, name 1 of the 10 kinds of change and give a reason. A change that keeps
the problem must still solve the original pain; a change of customer need
must test the new need and solution. Without that test, mark it unproven. Detail: `references/course-change.md`.

### 9. Find root causes

For an outage, a churn spike or another failure, ask "why" about each answer,
about 5 levels deep. Branch where there is more than 1 cause (for example
prevention and detection) and verify each link. Give a remedy at each level, sized to that level,
starting with the fast patch and ending with a change to team process. Never halt at the
first answer, and do not blame a person. Detail: `references/root-cause.md`.

### 10. Shrink the batch

When the plan has long release cycles or 1 big launch, advise smaller units
of work. The smallest unit is each change released on its own, behind a
feature switch, rolled out in steps. Detail: `references/small-batches.md`.

### 11. Lay out the phases

List 3 phases in sequence: first confirm the pain and a real commitment, next confirm that
users remain (and recommend the product without help, if growth depends on referrals), and last scale with sound unit economics.
Warn against starting phase 3 early. Fit the advice to the setting. Detail:
`references/phases-and-settings.md`.

### 12. Go deeper on request

When the user asks for more on 1 area, stay on that area and use the
reference file that covers it. Topics: advice for each setting, how to map and
score bets, the experiment template, public company stories of success,
how to run a root-cause session, how to tune each growth model, progress boards
and milestone-based funding, choosing metrics and interpreting cohort data, how to choose and
scope a minimum product, the signs that call for a change and the review session, and
small-batch delivery.

## Output of a graded review

1. Score `N/10` and the 1 weakest check.
2. Bets in danger order, each with a test.
3. An experiment: question, measure, pass threshold, sample, smallest build,
   deadline and stop rule, inconclusive case, response to a fail.
4. The chosen style of first version, with the reason it suits the bet.
5. Each vanity total with its decision-grade replacement.
6. The rules that decide between a change and holding course, plus the type of change if one applies.
7. When a failure is in scope: the verified cause chains with a remedy per level.

Leave out a part that the material does not touch, and say so in 1 line. A
request about 1 topic gets only that part.

## Rules

- A grade is always an integer between 0 and 10, summed from the 5 checks.
- A graded review always points to a single weakest check.
- Observed customer actions outrank customer statements.
- Cite books by title and author only. Give no link, no shop page and no
  tracking tag. Reading list: `references/reading.md`.
- Name no other skill in a reply. The graph links only help find skills.

## What this skill touches

Only the conversation. The skill contacts no host on the network, opens no file,
saves no file and launches no program. Every calculation (referral factor, value
to cost ratio) is done in the reply.

## References

- `references/grading.md`: rubric, bands, worked example
- `references/bets.md`: belief kinds, ranking, test approaches
- `references/experiments.md`: backward template, first-version styles
- `references/measures.md`: vanity versus decision numbers, cohorts, dashboards
- `references/growth.md`: the 3 models and their arithmetic
- `references/course-change.md`: signals, the 10 kinds, the review meeting
- `references/root-cause.md`: running a 5-why session
- `references/small-batches.md`: smaller delivery units
- `references/phases-and-settings.md`: the 3 phases and per-setting advice
- `references/examples.md`: public company stories
- `references/reading.md`: books by title and author
