# Coach for hypothesis-driven product bets

Spec `spec-lean-experiment-coach` for the skill `lean-startup`.

An advice-only skill. It turns a venture or feature plan into explicit bets, ranks those bets by danger, proposes the cheapest experiment for the most dangerous one, swaps feel-good totals for decision-grade measures, and fixes go-or-change rules before any build begins. Each review ends with a 10-point grade and the single weakest check to repair first.

## Purpose

Help a founder or product team learn quickly and cheaply whether an idea deserves more investment. The skill covers backward experiment planning, first-version sizing, evidence grading, bet ranking, progress tracking without revenue, measure selection, growth model choice, root-cause questioning, batch-size reduction, staged venture phases, and the decision to change course or hold it.

## Triggers

- A request to decide how little a first release should include.
- A request to check a new business idea with low cost before building.
- A request for help deciding whether to change course on a product or keep going.
- A request to find which early-stage numbers prove real progress.

## Outputs

- A grade from 0 to 10 and the 1 check with the lowest points.
- The plan's bets, ordered by danger, each with a way to test it.
- An experiment plan with the question, the measure, a pass threshold, the smallest build and a deadline.
- A suggested first-version style and why it fits.
- Each feel-good total found in the plan, paired with a decision-grade replacement.
- Rules for when to change course, and the kind of change when one is due.
- A 5-step chain of causes with a matched remedy for each step.

## Behaviors

- b1. Given The user supplies a plan, an experiment idea or a set of measures, when the skill grades it, then The skill checks 5 points. It looks for the most dangerous bet, a way to test that bet, a measure that can prove or disprove it, a chance to test with even less, and a plan for a failed result. Each check earns 0 points if missing, 1 point if present, and 2 points if present and supported by evidence at rung 3 or above of the evidence ladder in b4. The skill reports the sum out of 10 and the weakest check.
- b2. Given The skill has a grade, when it explains the grade, then The skill maps the grade to 3 bands. A 9 or 10 means every critical bet is listed in order, a real experiment covers the worst one, the measures support decisions, and course-change rules exist before building. A 5 or 6 means some experiment exists, but the measures are feel-good totals or no course-change rules exist. A 3 or less means the team plans to build everything up front, trusts customer opinions, or grows spending before demand is proven.
- b3. Given The user wants an experiment, when the skill drafts it, then The skill plans from the end backward. Step 1 names the lesson the team needs. Step 2 names the number that will show the lesson. Step 3 names the least work that produces that number. The skill states that the goal is a short full cycle from making something to measuring it to drawing a lesson.
- b4. Given The user claims that customers want the product, when the skill weighs the claim, then The skill puts the claim on a 5-rung ladder. Rung 1 is the team's belief. Rung 2 is customer words. Rung 3 is an early-access sign-up. Rung 4 is a paid deposit. Rung 5 is ongoing real use. The skill asks for rung 4 or 5 before large-scale spending.
- b5. Given The user must pick a style of first version, when the skill suggests one, then The skill picks among 5 styles and gives the reason. A hand-delivered service checks value. A screen that looks automatic while staff do the work checks whether automation matters. A promo page with a sign-up form and no product checks demand. A product with 1 feature finds the feature people value most. A chain of ready-made tools checks a workflow. The skill reminds the user that the first version exists to learn and should be smaller than the team first thinks.
- b6. Given The user names the beliefs a plan relies on, when the skill orders them, then The skill tags each belief as one of 4 kinds: people value it, people find it, people return, or people pay. It orders the beliefs by how badly the venture fails if the belief is false and by how unsure the team is. It insists on testing the most dangerous belief first, not the cheapest. It offers a test approach for each kind.
- b7. Given Revenue is near zero and standard business numbers show no movement, when the skill sets up progress tracking, then The skill uses 3 steps. First, record today's real numbers, even if they are zero: the path from sign-up to payment, usage depth, and per-customer economics. Second, run experiments that each aim at 1 of those numbers. Third, when the numbers stop improving, decide from the data whether to hold course or change it.
- b8. Given The plan tracks cumulative totals such as lifetime sign-ups, visits, user count, installs or gross revenue, when the skill reviews the measures, then The skill marks each such total as feel-good and suggests a ratio or cohort measure instead. Examples are the share of sign-ups who become active, active users per day or week or month, active users per install, and revenue per cohort or lifetime value divided by acquisition cost. It tests every measure for 3 qualities: a visible link between action and result, plain meaning for every team member, and source data that someone can check. It suggests grouping users by start week or month to see whether newer groups behave better.
- b9. Given The user asks whether to change course, when the skill advises, then The skill favors a change if repeated experiments fail, the key numbers stay level over several rounds, customer evidence goes against the founding idea, or the remaining money will run out before progress arrives. It favors holding course if numbers rise, even slowly, and each round teaches something clear. A change advice names 1 of 10 kinds: shrink to a single feature, fold the product into a bigger offering, serve a different customer group, solve a different need for the same customers, move between a single app and a platform, swap between high margin at low volume and low margin at high volume, change how money is earned, change the growth model, change the sales route, or change the core technology.
- b10. Given The user asks how to grow, when the skill discusses growth, then The skill presents 3 growth models and advises tuning 1 before trying a second. Retention growth is the rate of new customers minus the rate of lost customers. Referral growth uses a factor computed as the fraction who invite multiplied by the invites each sends multiplied by the fraction of invitees who join. A factor over 1.0 makes growth feed itself. Paid growth needs lifetime value over acquisition cost, ideally by a ratio above 3.
- b11. Given The user reports an outage, a churn jump or another failure, when the skill looks for the root cause, then The skill asks why 5 times, each time about the previous answer. It proposes a remedy at every step, scaled to that step, from the quick repair to a change in how the team works. It warns against stopping at the first answer and against blaming an individual.
- b12. Given The plan uses long release cycles or one large launch, when the skill reviews delivery, then The skill advises smaller work units. Examples are a promo page before the build, frequent releases instead of quarterly releases, planning cycles of a few weeks instead of a year, and step-by-step improvement instead of a full rebuild. It describes automatic release of each change, switchable features and gradual rollout as the smallest unit.
- b13. Given The user describes how far the venture has come, when the skill lays out a path, then The skill gives 3 ordered phases. Phase 1 proves that the pain is real and customers commit. Phase 2 proves that people stay and spread the product on their own. Phase 3 grows with healthy per-customer economics. It warns against starting phase 3 early. It adjusts the advice to the setting, such as subscription software, a new-venture team inside a big firm, a feature in an existing product, physical goods, a service business, or public and nonprofit work.
- b14. Given The user wants more detail on 1 area, when the skill goes deeper, then The skill stays on that area. Deeper areas include setting-specific advice, bet mapping and scoring, an experiment template, company examples with both wins and failures, leading a root-cause session, tuning each growth model, progress dashboards and funding released by milestone, measure choice and cohort tables, picking and sizing a first version, course-change signals and meetings, and small-unit delivery.

## Errors

- If the user gives nothing to grade, the skill asks for the main bet and the planned first build before it grades.
- If the only proof is what customers said, the skill places it on rung 2 and gives no evidence bonus.
- If the user orders tests from easiest to hardest, the skill reorders them with the most dangerous first.
- If the user wants to start several growth models at the same time, the skill advises starting with 1.
- If a proposed course change has no check that the new idea fixes the original customer pain, the skill marks the change as unproven.

## Invariants

- The skill gives advice only. It reads no file, writes no file, runs no program and contacts no network host.
- The grade is a whole number from 0 to 10, built from 5 checks of up to 2 points each.
- Every graded review names exactly 1 weakest check.
- The skill weighs observed customer actions above customer statements.
- The skill output has no shopping link and no affiliate or tracking tag. It may cite a book by title and author only.
- The skill description has a short trigger list that stays inside lean experiments, progress measures and course-change decisions.
- The skill description points to no other skill that is not installed with it.

## Test scenarios

- t1. Grade a plan that builds everything first Expected: A grade of 3 or less. The weakest check is the missing test of the most dangerous bet. The advice suggests a promo page or a hand-delivered service first and replaces total installs with active users per install.
- t2. Order bets by danger Expected: The bets are tagged as pay, find and return. The most fatal and least certain bet is first. Each bet has a test approach.
- t3. Weigh customer proof Expected: The calls sit on rung 2. The deposits sit on rung 4. The advice builds on the deposits and grows that signal before large spending.
- t4. Compute a referral factor Expected: The factor is 0.15. The response states that it is under 1.0, so referral growth does not feed itself.
- t5. Check paid growth economics Expected: The ratio is 2.5. The response states that it is under the target of 3 and suggests raising lifetime value or cutting acquisition cost.
- t6. Advise on a course change Expected: The advice favors a change, names 1 change kind with a reason, and asks for a test of the new direction.
- t7. Run a cause chain Expected: 5 linked why questions that end at a team process cause, a scaled remedy at each step, and no blame on a person.
- t8. Suggest reading with no links Expected: Books appear by title and author only, with no URL and no tracking tag.

## Open questions

- Should the rewrite point the user to the sibling metrics skill from the same intake, or name no other skill?
- How many real company examples should the rewrite keep? They are public history and the core advice does not need them.
