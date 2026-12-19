# Customer job analysis guide

Spec `spec-customer-job-analysis` for the skill `jobs-to-be-done`.

A guidance skill that helps a product person find the progress a customer seeks in a given situation, express it as a product-free statement, map the forces for and against switching, separate the purchase decision from the repeated use decision, find competition outside the category, plan past-focused interviews, choose job-based metrics, and score the current practice out of 10 with the rows to fix.

## Purpose

Help a user analyze the job a customer hires a product for, and apply that analysis to discovery, positioning, competition, pricing, metrics, churn and team adoption.

## Triggers

- The user asks why customers buy, switch away from, or never adopt a product.
- The user asks what need or job a product or feature serves.
- The user investigates churn, low activation, or customers who buy but do not use the product.
- The user wants to map competitors, including alternatives from other categories or doing nothing.
- The user asks about product-market fit, a value proposition, or positioning grounded in customer needs.
- The user asks about the functional, emotional and social sides of a customer need.
- The user prepares customer interviews about a past purchase or a past cancellation.
- The user wants to move a team or an organization from shipping features to measuring customer progress.

## Outputs

- A job statement in the three-part form: situation, desired progress, expected result, with no product or solution named.
- A three-dimension breakdown of the job: functional, emotional, social.
- A forces map with the 4 forces and suggested interventions for the 2 forces that resist change.
- A split of purchase-moment signals and repeated-use signals, with separate metrics for each.
- A competition map that lists same-category rivals, other-category alternatives, workarounds and non-consumption.
- An interview guide that walks a customer back through the timeline of a past decision.
- A symptom-to-cause table for adoption or churn problems with a next action for each row.
- A set of job-based metrics to replace activity metrics.
- Draft positioning or marketing lines built from the situation and the progress, not from product features.
- A score from 0 to 10 with its band and the named diagnostic rows that fail.

## Public contract

- file-format `job statement`: Three slots in order: the situation, the progress the customer wants, the result that follows. No product or solution name.
- file-format `positioning statement`: Seven slots in order: target customers in a situation, the job, the offering, the frame of reference, why it does the job better, the main alternative, the key differentiator.
- constant `score scale`: 0 to 10: 7 diagnostic checks at 1 point each, plus 3 depth points. Bands: 9 to 10 strong, 5 to 6 partial, 3 or less product-first. Scores 4, 7 and 8 are reported as closer to the nearest band.
- constant `forces of progress`: 4 forces: push, pull, anxiety, habit. Switching needs push plus pull to exceed anxiety plus habit.
- constant `job dimensions`: 3 dimensions: functional, emotional, social.

## Behaviors

- b1. Given The user describes a product, a feature or a customer problem., when The user asks what job the customer is trying to get done., then The skill writes a job statement with 3 parts (the situation, the progress wanted, the result that follows), checks that it names no product or solution, and lists the functional, emotional and social dimensions separately.
- b2. Given A job statement names the user's product, a brand or a specific solution., when The skill reviews the statement., then The skill flags it as product-first framing and rewrites it so that only the situation, the progress and the result remain.
- b3. Given A job statement is either a single click-level task or a vague life goal., when The skill reviews the statement., then The skill flags the level as too narrow or too broad and proposes a version that is specific enough to build for and open enough to permit different solutions.
- b4. Given The user plans to win customers from a current solution., when The user asks how to drive adoption or switching., then The skill maps 4 forces: frustration with the present (push), attraction of the new option (pull), fear of the new option (anxiety) and comfort with the present behavior (habit). It states that switching happens only when push plus pull exceed anxiety plus habit, and it proposes actions that lower anxiety and habit, not only actions that raise pull.
- b5. Given The user reports good sign-up or sales numbers but poor ongoing use or retention., when The user asks for the cause., then The skill separates the one-time purchase decision from the repeated decision to use the product in the moment, identifies the problem as a repeated-use failure, and proposes separate metrics for first use after purchase and for regular active use.
- b6. Given The user lists competitors only from the same product category., when The user asks for a competitive analysis., then The skill builds a list of everything a customer could hire for the same job in 4 groups: same-category rivals, other-category alternatives, do-it-yourself workarounds and non-consumption. For each entry it names why customers pick it, which dimension it serves best and which trade-off they accept.
- b7. Given The user wants to position a product., when The user asks for a positioning statement., then The skill fills a positioning template with these slots in order: target customers and their situation, the job, the offering, the frame of reference, why it does the job better, the main alternative, and the key differentiator. It positions against the real alternative, which is often a manual method or doing nothing.
- b8. Given The user asks how to price a product., when The skill gives pricing guidance., then The skill bases the price ceiling on the value of the job to the customer, compares against the full cost of each alternative including time and effort, and names the conditions that justify a premium: serving neglected emotional or social dimensions, lowering risk in high-stakes decisions, or saving significant time or effort.
- b9. Given The user prepares customer interviews., when The user asks for questions., then The skill produces a guide that walks the customer backward through real past events in stages: first thought, passive looking, active search, decision, purchase and experience. It asks only about what happened, never about hypothetical future behavior, and never names the user's solution or its benefits in a question.
- b10. Given The user wants to learn from customers who cancelled., when The user asks for a churn or exit interview., then The skill produces questions that cover the original reason for buying, how well the product helped, the moment the customer started to look elsewhere, the replacement, the final trigger to leave and the one change that would have kept them. It advises running it within about 1 week of cancellation, and running new-customer interviews within about 2 weeks of purchase.
- b11. Given The user describes a symptom such as low awareness, low trial, trial without purchase, purchase without use, or use followed by churn., when The user asks for a diagnosis., then The skill maps the symptom to its probable cause (poorly expressed job, anxiety stronger than pull, product that does not do the job, lost repeated-use moment, changed job or a better alternative) and gives the next action.
- b12. Given The user describes a churn pattern., when The user asks what to investigate., then The skill classifies the pattern (early churn under 30 days, churn after a first success, churn after a competitor appears, churn with complaints of complexity, churn with no replacement) and names the probable cause and the area to investigate for each, then gives a response for each of the 5 reasons customers drop a product: changed job, better alternative, job never done, accumulated friction, shifted priorities.
- b13. Given The user tracks activity metrics such as daily active users, time in app, feature adoption, satisfaction score or churn rate., when The user asks for better metrics., then The skill proposes a job-based replacement for each: share of jobs completed, time to complete the job, whether a feature advances the job, whether the customer would hire the product again for this job, and leading signals that a customer has started to look for alternatives.
- b14. Given The user wants to find new opportunities., when The user asks where unmet jobs hide., then The skill lists 5 sources to examine: workarounds and combined products, non-consumption, negative emotions such as frustration or embarrassment, unexpected uses or unexpected customer groups, and specific moments of struggle. It gives sample past-focused questions for each source.
- b15. Given The user wants a full picture of a customer's jobs., when The user asks for a map of related jobs., then The skill builds a job map with the main job, related jobs, emotional jobs, social jobs and the jobs at each stage of ownership (purchase, setup, use, maintenance, upgrade, disposal). It recommends 10 to 20 timeline interviews, then clustering the jobs and ranking them by importance and by how poorly they are served.
- b16. Given The user has a prototype or a new concept., when The user asks how to test it., then The skill tells the user to recreate the situation in which the job arises, to measure whether the person completes the job, how long it takes, how they feel, whether they would show it to others and whether they would use it again, to test the full experience from discovery to ongoing use, and to ask whether the person would drop their current solution for it.
- b17. Given The user is deciding whether to build a feature, enter a market, or respond to a competitor., when The user asks for a decision aid., then The skill gives a short yes-or-no question set for the decision, with the meaning of each answer, and warns against copying a competitor feature before the user checks which job it serves and whether the user's own customers have that job.
- b18. Given The user meets resistance to a job-focused approach inside an organization., when The user asks how to win support or how to roll it out., then The skill names the usual objections and a reply to each, frames the benefits in executive terms (fewer failed launches, retention, differentiation, new markets), proposes a small pilot of about 10 interviews over about 2 weeks tied to 1 product decision, gives a phased rollout from awareness to pilot to expansion to integration, and lists leading and lagging adoption indicators and anti-patterns.
- b19. Given The user wants to know how mature their job practice is., when The user asks for a score, or the skill finishes an analysis., then The skill scores the practice out of 10. It gives 1 point for each of 7 yes-or-no checks: (1) a job statement in the 3-part form exists and comes from customer evidence; (2) the team has run past-focused timeline interviews with recent buyers or recent leavers; (3) all 4 forces are mapped; (4) the competition list goes beyond the same category to other-category alternatives and workarounds; (5) purchase-moment and repeated-use metrics are tracked separately; (6) each planned or shipped feature is linked to the part of the job it advances; (7) metrics measure job progress, such as completion or time to complete, and not only activity. It adds 1 depth point each when all 3 dimensions have evidence, when the job statement names no product or solution, and when the competition list includes non-consumption. Bands: 9 to 10 strong, 5 to 6 partial, 3 or less product-first. For 4, 7 or 8 the skill says which band the score is closer to. It states the score, the band, each failed check and 1 fix per failed check.
- b20. Given The user asks for marketing copy., when The skill drafts lines., then The skill leads with the situation the customer recognizes and the progress they want, reuses the customer's own words from interviews, covers the emotional and social dimensions as well as the functional one, and writes different lines for the purchase moment (the promise) and for the repeated-use moment (ease).

## Errors

- If the user gives too little detail to judge a score check, the skill asks about that check instead of guessing a yes.
- If the user gives no situation, the skill asks what was happening when the customer started to look for a solution before it writes a job statement.
- If the user segments customers only by demographics, the skill explains that age, gender or income may track a need loosely but never give its cause, and it asks for the situation instead.
- If the user asks customers what they want or asks hypothetical questions, the skill states that such answers are after-the-fact reasons and rewrites the questions to cover past events.
- If the user improves only the attraction of the new product, the skill states that the forces of fear and habit still block switching and proposes actions for them.
- If the evidence for the emotional or social dimension is missing, the skill marks that dimension as unknown and recommends interviews to fill it, and it does not invent the answer.
- If the user wants to build a simpler copy of an existing product for a smaller customer group, the skill checks whether that group has a different job that needs a different product.

## Invariants

- A job statement never names the user's product, a brand or a specific solution.
- Every job analysis covers all 3 dimensions: functional, emotional and social.
- Every competition map includes non-consumption.
- Every forces analysis includes all 4 forces.
- Interview questions ask only about past events and never lead the subject toward a solution.
- Purchase-moment metrics and repeated-use metrics stay separate.
- Every score is an integer from 0 to 10 and comes with the list of failed checks.
- The skill gives no retail or affiliate links. When it recommends further reading it gives only a plain title and authors.
- The skill does not hand off to, or tell the user to load, any other skill that is not bundled with it.
- The skill is advice only. It reads and writes no files, runs no programs and contacts no network host.

## Test scenarios

- t1. Product-first job statement is rewritten. Expected: The skill flags the product name, and rewrites to the three-part form, for example: when I travel for several days and leave my plants alone, I want them to stay healthy without help from a neighbor, so I can come home without guilt or dead plants. It lists functional, emotional and social dimensions.
- t2. Retention problem is classified as a repeated-use failure. Expected: The skill identifies a repeated-use failure, not a purchase failure, recommends separate metrics for first cooked meal after purchase and for weekly boxes cooked, and suggests reducing friction at the cooking moment.
- t3. Competition map goes beyond the category. Expected: The skill lists same-category apps, other-category alternatives such as podcasts, tutors and subtitled films, workarounds such as paper cards, and doing nothing. Each entry has a reason for hire and the dimension it serves best.
- t4. Forces analysis addresses resistance to change. Expected: The skill maps push, pull, anxiety and habit, notes that the templates raise pull only, and proposes actions such as a one-step spreadsheet import and a free trial with no card to lower habit and anxiety.
- t5. Interview questions are rewritten to past events. Expected: The skill flags both as hypothetical and leading, and replaces them with questions such as: tell me about the last time you lost a file, what were you doing then, and what did you try first.
- t6. Score with failing checks. Expected: Checks 1 and 2 pass. Checks 3, 4, 5 and 7 fail. The depth point for a product-free statement passes, and the depth points for dimensions and non-consumption fail. The skill asks about check 6 because the input does not answer it. The score is 3 (band product-first), or 4 if check 6 passes. The output names each failed check and gives 1 fix for each.
- t7. Churn pattern diagnosis. Expected: The skill classifies the pattern as churn after a first success, asks whether the job is a once-a-year job, and suggests options such as accepting seasonal churn, a related job between deadlines, or pricing per use.
- t8. Further reading contains no links and no hand-off to other skills. Expected: The skill names reading by title and author only, with no web link, and does not tell the user to load any skill that is not bundled with it.

## Open questions

- The draft did not name the 7 diagnostic checks. Behavior b19 now defines 7 checks from the behaviors of this spec. Behavior b19 also adds a rule for scores 4, 7 and 8, which had no band. The operator can replace either choice.
- The mitigation plan holds 2 low-severity findings with a rewrite disposition for this skill and no SUP or OPQ entries. I reflected both findings as invariants: no affiliate or retail links, and no hand-off to skills that are not bundled.
- The source uses well-known public business examples to illustrate the method. The writer must choose new illustrative examples.
