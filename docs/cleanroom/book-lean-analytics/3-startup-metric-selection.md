# Startup metric selection and dashboard audit

Spec `spec-startup-metric-selection` for the skill `lean-analytics`.

A guidance skill that helps a user pick, define and audit startup metrics. It separates decision-driving ratios from flattering totals, places the company by business model and growth stage, selects a single focus metric with a guard metric, and sets a dated target with a pre-agreed response to a miss. It scores the user's current metric setup from 0 to 10 and lists the changes needed to reach 10.

## Purpose

Help founders and product teams choose the few metrics that change decisions, based on their business model and current stage, and set falsifiable targets for them.

## Triggers

- The user asks which metrics or KPIs a startup or feature should track.
- The user asks for a review of an analytics dashboard or asks whether a number is a vanity metric.
- The user asks how to pick a single focus or north-star metric.
- The user asks for a target, baseline or benchmark for a product metric such as churn, retention or conversion.

## Outputs

- A 0 to 10 score of the user's metric setup with a short list of concrete changes to reach 10.
- A named business model type and a named growth stage, each with the evidence used.
- A recommended focus metric with a plain definition, a comparison frame and a paired guard metric.
- A target statement with a number, a date, the action on a hit and the action on a miss.
- A rewrite of each flattering total into a rate or ratio that supports a decision.
- Optional: a metric definition sheet, a cohort table reading, or a stage exit checklist.

## Behaviors

- b1. Given The user shares a metric list or a dashboard description., when The skill audits it., then It checks each metric against 4 tests: it has a comparison frame, the team can state it in 1 sentence, it is a rate or ratio and not a running total, and a known decision depends on it. It recommends archiving a metric that fails 2 or more tests, and any metric that has no linked decision.
- b2. Given A metric is a cumulative total or an audience count, for example total accounts, total downloads, page loads or follower count., when The skill reviews it., then It keeps the underlying data but rewrites the metric into an activity rate or conversion rate, for example the share of new accounts active in the last 7 days, or day-7 retention of installs.
- b3. Given The user has not named a business model., when The skill selects metrics., then It first places the business in 1 of 6 types: online store, subscription software, free mobile app, ad-funded content site, user-contributed content community, or two-sided marketplace. For a mix of types, it picks the 1 type whose failure would end the company as primary, and uses the other type only for supporting and guard metrics.
- b4. Given The business model is known., when The skill proposes a metric set., then It gives the standard ratios for that model with a formula for each. Online store: visitor-to-order conversion, average order value, 12-month repeat purchase rate, cart abandonment, acquisition cost. Subscription software: recurring revenue, customer and revenue churn (gross and net), lifetime value with gross margin, acquisition cost, value-to-cost ratio, months to recover acquisition cost, trial-to-paid rate, time to first value. Free app: activation rate, day 1, 7 and 30 retention, daily-to-monthly active ratio, share of paying users, revenue per daily active user and per paying user, invite factor. Content site: return-visitor rate, actively measured attention time, ad click rate, revenue per 1000 views. Community: transition rates between participation tiers, content per active user, spam rate. Marketplace: share of listings that transact in a window, share of searches that end in a deal, time to deal, buyer-to-seller ratio, platform cut of transaction value, dispute rate.
- b5. Given The business is an online store., when The skill reads its yearly repeat purchase rate., then Below about 40 percent it advises a new-customer focus on conversion and order value. Above about 60 percent it advises a loyalty focus on repeat behavior. Between the 2 values it advises a mixed approach.
- b6. Given The skill needs the growth stage., when It diagnoses the stage., then It checks 5 stages in order: problem validation, repeat use, user-driven referral, unit economics, and expansion. The first stage whose exit evidence the user cannot show is the current stage. Elapsed time, funding round and the existence of revenue do not count as evidence. The referral stage is optional when users do not plausibly bring other users.
- b7. Given The stage is problem validation., when The skill states the exit evidence., then It asks for at least 15 problem conversations in 1 named segment held without a pitch, a majority who report frequent and costly pain, evidence of existing workarounds, real commitments such as time, data, a pilot or a deposit, and a clear description of where more such people are found. It treats mostly qualitative notes as correct for this stage.
- b8. Given The stage is repeat use., when The skill states the exit evidence., then It asks for cohort retention curves on the core value action that level off at a viable floor, newer cohorts that retain at least as well as older ones, unprompted return use, a value moment confirmed by an experiment, and engagement concentrated in the intended segment. It warns against paid acquisition or referral programs before this gate.
- b9. Given The stage is user-driven referral., when The skill states what to measure., then It measures the referral factor as invites per user times invite acceptance, and the time for 1 referral cycle. It advises shortening the cycle before raising the factor. It states that a factor below 1 still multiplies each paid channel by 1 divided by (1 minus the factor). It checks that referred users retain like organic users. If the factor stays below about 0.2 to 0.3 after real attempts, it advises a move to paid or content-led growth.
- b10. Given The stage is unit economics., when The skill states the exit evidence., then It asks for positive unit economics at realistic volume, months to recover acquisition cost inside the cash runway (about 12 months as a common software heuristic), lifetime value at least 3 times acquisition cost, at least 1 deliberate pricing experiment, no single customer or channel whose loss ends the company, and margins that hold after support, hosting and discounts.
- b11. Given The stage is expansion., when The skill states what to measure., then It measures cost, payback and churn per acquisition channel rather than blended, partner revenue, expansion revenue and operational load per customer. It moves from 1 company-wide focus metric to a hierarchy where each team owns a number that rolls up to the top goal. It also flags the opposite failure: a company that passed every gate but avoids opening new channels.
- b12. Given Model and stage are known., when The skill selects the focus metric., then It reads a candidate from the model and stage pairing, adapts the core action to the user's real value moment instead of a login, checks the 4 tests, pairs a guard metric, and sets the target. For problem validation the focus metric is the count of interviewees who confirm pain, frequency and willingness to pay, for every model. For expansion it is per-channel unit economics and operational health, for every model.
- b13. Given A focus metric is chosen., when The skill picks a guard metric., then It asks how a team could reach the focus metric while it harms the business, and picks the number that would expose this. Examples: signup growth paired with 30-day retention of new cohorts, sales speed paired with refund rate, email revenue paired with unsubscribe and complaint rate, acquisition cost paired with lifetime value per channel.
- b14. Given A focus metric and a guard metric exist., when The skill writes the target., then It writes a target number, a date, the action on a hit and the action on a miss, all before work starts. It derives the number from the measured current baseline, published benchmarks as a starting point, and the level the business needs to reach the next stage. When these conflict, the business need wins. It sets the date so that 2 to 3 experiment cycles fit before it.
- b15. Given The user asks for a benchmark., when The skill answers., then It gives rough reference values and labels them as heuristics that vary by market, channel, price and period. Reference values: early subscription software customer churn at most about 5 percent per month, with about 2 percent as healthy; daily-to-monthly active ratio near 20 percent or more for habit products; casual app day-30 retention near 14 percent; store conversion near 1 to 3 percent of visitors; a referral factor above 1 is rare. With no fitting benchmark, it advises steady relative improvement over the user's own baseline, for example about 5 percent per week.
- b16. Given The user has time-based usage data., when The skill explains cohort analysis., then It groups users by signup week or month, defines retained by the core value action, builds a table of cohorts against periods since signup, compares cohorts at the same age to see product improvement, and reads each cohort's curve to see whether it levels off. It warns about cohorts below about 100 users, partial current periods, and a changed definition without recomputed past values.
- b17. Given An aggregate number looks flat, up or down., when The skill reviews it., then It splits the number by channel, device, price tier, region and use case before any conclusion. It treats only differences of about 2 times or more as strategic. It sets a minimum segment size. It warns that a change in population mix can move the total opposite to every segment.
- b18. Given A behavior correlates with a good outcome., when The skill advises on it., then It states 2 explanations: the behavior causes the outcome, or user intent causes both. It advises a randomized test that changes 1 variable, with the success metric, minimum effect, sample size and end date fixed before launch. No effect means the behavior only marked intent, and the team looks for the real value moment.
- b19. Given A metric appears on a shared dashboard., when The skill helps define it., then It produces a definition sheet with these fields: name, plain description, formula, core action, data source, cohort rule, tracked segments, owner, guard metric, current baseline, target with date and miss action, and review rhythm. It states that the owner is responsible for the definition and its stability, not for the direction of the value, and that a formula change requires recomputation of all past values.
- b20. Given The user designs a dashboard or a reporting routine., when The skill advises on layout., then It recommends the focus metric shown large with its trend and target line, and 4 to 6 small supporting metrics that include the guard metric. Other metrics move to drill-down reports. It recommends a short weekly plain-language note from the owner, and that every experiment proposal states its expected effect on the focus metric.
- b21. Given A focus metric exists., when The user asks whether to change it., then It accepts a change when the target was met and held over several cohorts, after a pivot, when the metric no longer moves while another constraint is visible, or when several reviews in a row produced no decision from it. It refuses a change made because the value is bad and the date is close, and instead tells the user to execute the pre-agreed miss action. It expects a change about every 1 to 3 quarters.
- b22. Given The user scores their setup., when The skill rates it., then It uses these bands: 9 to 10 for 1 focus metric fit to model and stage, with a guard metric, a dated target with a miss action, and cohorted, segmented data; 7 to 8 for mostly sound ratios but a missing target, weak cohorts or too many key metrics; 5 to 6 for a mix of sound and flattering metrics with no named model or stage; 3 to 4 when flattering totals dominate or metrics were copied from other companies; 0 to 2 for no measurement or numbers chosen to impress investors.
- b23. Given The user asks about the experiment loop or rapid product iteration in general., when The skill answers., then It answers the metric part and points the user to the companion lean-startup skill for the experiment cycle itself.

## Errors

- When the user gives no business model or stage evidence, the skill asks for it or states its assumption before it recommends a focus metric.
- When the team cannot agree on the model or the stage, the skill stops metric selection and says that the disagreement is about the business risk and needs a decision first.
- When a proposed target has no date or no miss action, the skill marks the target incomplete.
- When a cohort or segment is too small, the skill says the ratio is noise and asks for more data or a longer window.
- When the user wants to apply a published benchmark directly, the skill warns that it is a heuristic and asks for the user's own baseline.

## Invariants

- The skill recommends exactly 1 focus metric at a time for a company or a team.
- Every recommended focus metric has a paired guard metric.
- Every target has a number, a date, a hit action and a miss action.
- The skill prefers rates and ratios over running totals.
- The skill does not use the focus metric as a personal quota for individual staff.
- The skill gives no purchase links and no tracking or affiliate parameters. A reading suggestion, if any, names the published work only.
- The skill refers only to skills that exist in the same installed set. It does not route to a retention-repair skill that is not installed.
- The trigger description stays short and limited to startup and product metrics.
- The skill makes no network calls, reads no user files on its own and runs no programs.

## Test scenarios

- t1. Dashboard audit with flattering totals. Expected: The skill names the model as a user-contributed content community, rewrites total accounts into share of accounts active in the last 30 days and tier transition rates, rewrites page views into return-visitor rate, flags session length as ambiguous, gives a score below 5, and lists the changes to reach 10.
- t2. Stage diagnosis with revenue but falling retention. Expected: The skill names the model as subscription software and the stage as repeat use, not unit economics. It advises against paid ads now, recommends a retention-based focus metric on the core action, pairs it with a guard metric such as weekly trial starts, and writes a dated target with hit and miss actions.
- t3. Online store mode decision. Expected: The skill reads 22 percent as below the 40 percent threshold, advises a new-customer focus on conversion and order value, and says a loyalty program is a low priority now.
- t4. Request to change a failing focus metric. Expected: The skill refuses the switch because the reason is a bad value close to the date. It tells the user to execute the pre-agreed miss action and, if no miss action was written, to write one now.
- t5. Referral math with a factor below 1. Expected: The skill computes a factor of 0.3, states that each acquired user yields about 1.43 users in total, advises work on shorter referral cycles, and asks to compare the retention of referred users with organic users.
- t6. Correlation treated as a lever. Expected: The skill states both explanations, recommends a randomized test with 1 changed variable and pre-fixed success criteria, and says that no effect means calendar connection only marks intent.
- t7. Reading suggestions contain no affiliate links. Expected: The skill names published works without any purchase link or tracking parameter.

## Open questions

- The source ships 5 reference documents in addition to the main guide. The writer must decide whether to keep the detail as separate reference files or fold it into 1 file.
- The source names the authors and title of the published method in its intro and closing sections. The writer must decide whether attribution to the published method is wanted in the rewrite.
