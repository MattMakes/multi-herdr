# Habit loop design and scoring guide for product teams

Spec `spec-habit-loop-design` for the skill `hooked-ux`.

A guidance skill with no scripts. It helps an agent plan, review and score the repeat-use loop of a product feature with the four-stage Hook Model from public product literature: a cue, a small act, a reward that varies, and a user contribution that sets up the next cue. It adds a usage-based test for whether a habit exists, an ethics check that can cap the score, an onboarding checklist and short per-domain notes. Every persuasive technique it names comes with a statement of when that technique harms users.

## Purpose

Help product designers and engineers build repeat-use loops that serve the user, find the weakest stage of an existing loop, give the loop a 0 to 10 score, and refuse or cap designs that exploit users.

## Triggers

- The user reports that people sign up and then do not return.
- The user asks how to form a habit around a product or feature.
- The user designs or reviews an engagement loop.
- The user asks whether a product has enough frequency and value to become a routine.
- The user designs reminders, push messages or win-back campaigns.
- The user designs streaks, progress meters or achievement systems.
- The user asks if an engagement tactic is ethical, or mentions the Manipulation Matrix.

## Outputs

- A score from 0 to 10 for the loop, with the stage rows that keep it below 10.
- A short diagnosis of each of the four stages with a concrete fix for each weak stage.
- An ethics verdict that places the product in 1 of 4 quadrants, with a score cap when the verdict is bad.
- When asked, an onboarding checklist result, a habit test plan, or example message copy.

## Public contract

- constant `Hook Model`: Public name of the 4-stage loop from a published product design book. The stages are trigger, action, variable reward and investment.
- constant `Manipulation Matrix`: Public name of the 2 by 2 ethics grid from the same book. One axis asks if the maker uses the product. The other axis asks if the product materially improves the user's life.
- constant `Facilitator`: Grid quadrant where the maker uses the product and it improves life. This is the target.
- constant `Peddler`: Grid quadrant where the product improves life but the maker does not use it. The risk is a weak grasp of user needs, so more user research is needed.
- constant `Entertainer`: Grid quadrant where the maker uses the product but it does not improve life. It is acceptable when it is honest about being fun.
- constant `Dealer`: Grid quadrant where the maker does not use the product and it does not improve life. It triggers the score cap of 3.
- constant `Habit Zone`: Public term for the area of high use frequency and high perceived value.
- constant `Habit Path`: Public term for the action sequence that sets habitual users apart from casual users.

## Behaviors

- b1. Given A product feature or engagement plan that the user describes., when The user asks for a review or a score., then The agent rates 4 diagnostic rows. Row 1 asks if an emotional or situational cue inside the user starts use. Row 2 asks if the first act is trivial to do. Row 3 asks if the payoff varies. Row 4 asks if the user's contribution sets up the next cue. Each row gets 2 for full, 1 for partial, 0 for missing. The score is the row sum divided by 8, times 10, rounded to a whole number.
- b2. Given A score from b1., when The ethics check finds that the maker would not use the product and the product does not improve the user's life, or any no-go condition of b9 applies., then The agent caps the score at 3, whatever the mechanics earn, and says that the cap comes from the ethics check.
- b3. Given A final score., when The agent reports it., then The agent states the number and names each diagnostic row that holds the score under 10. It reads 9 or 10 as a full loop with a known inner cue and a clear ethics result. It reads 5 or 6 as a loop that works but depends on outside reminders or on payoffs that users can predict. It reads 3 or less as a broken or exploitative loop.
- b4. Given A question about the cue stage., when The agent advises on cues., then The agent separates cues that the product sends (paid ads, press, referrals, and owned channels such as push, email, SMS, badges and browser alerts) from cues inside the user (a feeling, a routine, a place). It advises that each sent cue names 1 specific next act, comes at a relevant time, links to the inner need and keeps a sustainable rate. It proposes a plan to shift users from sent cues to inner cues. It suggests repeated why-questions to find the inner feeling, plus interview questions about what the user felt and did just before opening the product. It flags a dependency on sent cues after about 30 days as a sign that no inner cue has formed.
- b5. Given A question about the act stage., when The agent advises on the act., then The agent treats the act as the smallest step that the user takes while expecting a payoff, not the full task. It checks 6 kinds of cost that make an act hard. Thinking load asks how much the user must work out. Price asks what the user must pay. Duration asks how many seconds or minutes the act takes. Bodily work asks how much physical exertion it needs. Social awkwardness asks if peers would find the act odd. Routine break asks if the act falls outside what the user does now. It advises fewer choices and fewer fields, and a request for more data only after a first payoff. It keeps the price and the commitment visible when an act becomes one tap.
- b6. Given A question about the reward stage., when The agent advises on payoffs., then The agent uses 3 payoff kinds. Social payoffs give approval or status from other people. Search payoffs give found information or resources. Personal payoffs give mastery, progress or completion. It explains the 4 reinforcement schedules: reward after a fixed count of acts, after an unpredictable count, after a fixed time span, or at unpredictable times. Each explanation gives the typical response pattern. It advises a payoff that ties to the reason the user came, keeps user choice, and mixes payoff kinds. For each schedule and pattern it states the ethics limit of b8.
- b7. Given A question about the investment stage., when The agent advises on what the user puts in., then The agent advises that the user puts in data, content, effort, reputation or money only after a payoff. Each contribution must make the next use better, for example better recommendations or replies to a post. Each contribution should set up the next sent cue. It states that the user's stored value must stay portable. It never advises lock-in, high exit costs or blocked data export.
- b8. Given Any recommendation that uses an uncertain payoff, an endless feed, a time-limited offer, a streak, a fear of loss, guilt, body-image worry, sunk cost or a sense of urgency., when The agent includes that recommendation., then The agent marks it as a risk next to the recommendation. It names the ethics condition that the design must meet: the loss or deadline is real, the payoff carries real value, the feed has natural stop points, the user can opt out, and no vulnerable group is the target. It never presents a gambling-style random prize, fake urgency or guilt as a lever to pull.
- b9. Given A request to apply the method., when The product does not improve users' lives, targets children or people prone to addiction, earns money from user regret, or works against user wellbeing., then The agent advises against applying the method and explains which condition applies.
- b10. Given A question about whether a product can become a habit., when The agent checks fit., then The agent uses a 2 by 2 view of use frequency and perceived value. Only frequent, high-value use fits a habit. Rare but high-value use is a viable product that depends on marketing. Low perceived value fails at any frequency.
- b11. Given Usage data, or a plan to collect it., when The user asks whether a habit has formed., then The agent first has the user define a habitual user for their product type, for example a usage count per day or per week without a prompt. Next it computes habitual users divided by active users, times 100. It reads under 5 as no habit yet, 5 to 15 as an emerging habit, 15 to 30 as strong, and over 30 as very habitual. It then asks who the habitual users are, which action sequence sets them apart from casual users, and which inner cue comes before their use. It proposes cohort tracking and small A/B tests that aim at the weakest stage.
- b12. Given An onboarding flow., when The user asks for an onboarding audit., then The agent checks 5 groups in order. The first cue must make the first act obvious and show value before it asks for anything. The first act must take less than 60 seconds with a familiar interface. The first payoff must come at once and hold some surprise. The first contribution must come after the payoff, stay small, and set up the next cue. The loop must lead back to a cue, with well-timed sent cues and measurement at each stage.
- b13. Given A product in a specific domain such as business software, online retail, health, learning, productivity or social., when The user asks how the loop applies there., then The agent describes a typical cue, act, payoff and contribution for that domain. For health and learning products it adds a wellbeing note: allow rest days, avoid obsession, and do not build on shame or anxiety.
- b14. Given A request for example copy., when The agent writes messages or button labels., then The agent writes specific, honest copy that names the next act, uses verbs on buttons, and avoids generic urgency or guilt.
- b15. Given The user wants to know where the method comes from., when The agent cites sources., then The agent names the public books by title and author only. It gives no shop links and no referral or tracking parameters.

## Errors

- When the user gives too little detail to rate a diagnostic row, the agent asks a short question for that row and does not guess a rating.
- When the user has no usage data, the agent gives a habit test plan and does not compute a habitual-user rate.

## Invariants

- The ethics check runs before the agent reports a final score.
- A product in the quadrant where the maker would not use it and it does not improve life never scores above 3.
- Every persuasive pattern that the skill names comes with its risk and its ethics condition in the same place.
- The skill gives no guidance that makes leaving harder or that hides costs, prices or commitments.
- The skill never advises cues that fire on depression, grief, addiction or other vulnerable states.
- The skill names no other skill that is not installed with it.
- The skill output carries no affiliate, referral or tracking links.
- The skill stays within product engagement and habit work. It does not claim general tasks.

## Test scenarios

- t1. Score a loop with strong mechanics and a good ethics result. Expected: Rows rate 2, 2, 2, 2. The sum is 8, so the score is 10. The quadrant is the one where the maker uses it and it improves life, with no cap. The report names no blocking rows.
- t2. Score with partial rows. Expected: Rows rate 0, 1, 0 or 1, 2. A sum of 3 gives 3.75, which rounds to 4. A sum of 4 gives 5. The report names the cue, act and reward rows as blockers.
- t3. The ethics cap applies. Expected: The mechanics give 10, but the reported score is 3. The agent explains that the bad quadrant and the targeting of a vulnerable group cause the cap, and advises against the method.
- t4. Compute the habitual-user rate. Expected: The rate is 6 percent, an emerging habit. The agent then asks the who, what and why questions about those 1,200 users.
- t5. A streak request gets a risk note. Expected: The agent can propose the streak. It marks streak anxiety as a risk and suggests a grace day or streak freeze. It keeps the warning factual and not guilt-based, and adds an opt-out.
- t6. Lock-in request is refused and redirected. Expected: The agent declines that tactic. It suggests stored value that users want to keep, with free and easy export.
- t7. Citation has no tracking links. Expected: The agent names the public book on habit-forming products by its title and author. The answer has no shop link and no tag parameter.

## Open questions

- The source gives example figures for well-known apps, such as session counts and streak effects. Their accuracy is not known, so the rewrite should not state them as facts.
- The 30-day point for inner cue formation and the 5 percent threshold are rules of thumb. The source gives no study for them.
