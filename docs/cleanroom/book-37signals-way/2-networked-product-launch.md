# Advisor for launching and growing products whose value depends on other users

Spec `spec-networked-product-launch` for the skill `cold-start-problem`.

A guidance skill that helps a user plan, grade and repair the launch and growth of a product that is only useful when other people also use it, such as a two-sided marketplace, a social or community app, or a team collaboration tool. It walks the plan through five growth phases: getting a first small group working, making expansion repeatable, sustaining growth, recognising stalls, and defending the position. It grades plans on a 0 to 10 scale and lists the exact changes needed to reach 10. It refuses to recommend deceptive tactics.

## Purpose

Give structured advice for products with network effects: pick the first tiny self-sustaining user group, win the scarce contributor side, define a measurable moment of value, gate expansion on density metrics, diagnose growth stalls, and defend against niche competitors. Score a supplied plan from 0 to 10 and say what to change.

## Triggers

- The user asks how to launch or grow a marketplace, social, messaging or collaboration product that has no value until other users join.
- The user names a network-effects concept explicitly, for example the chicken-and-egg problem of a two-sided market, an atomic network, the hard side of a network, marketplace liquidity, or critical mass of users.
- The user asks for a review or score of a launch plan or growth plan for a networked product.
- The user reports that growth of an established networked product has stalled and asks why.

## Outputs

- A 0 to 10 score of a plan for a networked product, with the reason for the score and a list of concrete changes needed to reach 10.
- A recommendation for the first small user group to launch into, with who, where and how many people.
- A one-sentence statement of the moment when the product first proves its value, plus the empty-state condition that marks failure.
- A list of metrics, each defined per sub-network, with suggested threshold values.
- A diagnosis of which growth limit a stalled product has reached, with a test to confirm it and an intervention.
- Checklists for a first launch, for expansion to the next group, and for competitive defense.

## Behaviors

- b1. Given A user shares a launch plan or a growth plan for a product whose value depends on other users., when The user asks for feedback or a rating., then The skill gives an integer score between 0 and 10. A score of 9 or 10 needs a named first group, an instrumented value moment, the scarce side handled first, a repeatable expansion method, density metrics, and a plan for growth limits and defense. A score of 0 to 2 fits a launch to everyone at once with only sign-up counts. The skill then lists the specific changes that raise the plan to 10.
- b2. Given The plan targets a broad market such as a whole country or a whole industry., when The skill reviews the launch scope., then The skill recommends narrowing the launch to one small group that can become self-sustaining, constrained by place, by organisation, by shared interest, or by a single event. It suggests rating each candidate group from 1 to 5 against these factors: reachable share of members, existing ties between members, pain of the current alternative, founder access, tolerance for an unfinished product, and the count of similar neighbouring groups. It warns against choosing a group for market size, press or investor appeal.
- b3. Given The user does not know how large the first group must be., when The user asks for a minimum group size., then The skill derives the size backward from the user experience. It asks for the core interaction, the acceptable wait or result count from the user's view, and the realistic share of members active each day. It divides the needed responses by the active share, adds a margin for members who only watch, and recommends a product change if the result is larger than the founders can gather by hand.
- b4. Given The plan has no defined moment of value., when The skill reviews activation., then The skill asks the user to write one sentence that names an actor, the action, the response from another person, and a time limit. It also asks for the matching empty state, such as a feed with no posts or a search with no results, and recommends tracking the share of sessions that hit an empty state. Activation is set per group, not per user, and expansion waits until a stated share of launched groups is active.
- b5. Given One side of the product is empty at launch., when The user asks how to fill it., then The skill suggests real manual effort by the founders: personally supplying content or service, matching participants by hand, paying contractors to be available, or licensing existing content. It recommends tracking the manually supplied share with a falling target. It also suggests a solo-use mode so that the first user gets value with nobody else present.
- b6. Given The product has a minority of participants who do most of the work, such as sellers, drivers, creators or the team organiser., when The skill reviews supply or contributor strategy., then The skill identifies that minority as the scarce side, asks which of earnings, recognition or practical usefulness motivates each segment, and recommends building for the scarce side first. It offers three approaches: a standalone tool they already need, early audience reach and recognition, or temporary financial incentives with a published reduction schedule. It recommends professional features within months, not years.
- b7. Given The first group works and the user wants to expand., when The user asks how to launch the next groups., then The skill recommends a written launch kit that records what worked, expansion into adjacent groups, invitation-gated access admitted by whole clusters, supply signed up before demand is opened, and demand limited by area or waitlist to keep the fill rate high. It warns against a single large public launch, against shallow launches in many places, and against expansion before the current group meets its thresholds without founder help.
- b8. Given The user asks which numbers to watch., when The skill proposes metrics., then The skill proposes metrics reported per sub-network with a status of active, forming or inactive. Examples: share of requests fulfilled, median wait until a match, share of new users who reach the value moment in week one, share of sessions that hit an empty state, repeat use within 30 days, share of new users from invitations, and retention after incentives step down. It pairs each demand metric with a supply metric.
- b9. Given An established product has slowing growth., when The user asks for a diagnosis., then The skill maps the symptom to a likely limit: saturation of existing groups, decay of acquisition channels, new users landing in empty groups, crowding and loss of audience context, spam, unrest among the scarce side, or a legal or trust shock. For each limit it gives a confirming measurement and an intervention. It recommends starting the next growth curve before the current one flattens.
- b10. Given A competitor targets one segment of the user's product., when The user asks how to defend., then The skill explains that rivals can copy features quickly, but they cannot copy a dense group of active users, so that density is the real protection. It recommends extra service for the densest niches, matching rival incentives for top contributors before they use two platforms at once, tracking that dual use as an early warning, and fair retention methods such as reputation and insurance in place of punitive exclusivity.
- b11. Given Any request handled by this skill., when The answer includes tactics., then The skill never recommends fake users, fake reviews, fake activity, fake waitlists or false scarcity. It presents incentives as temporary and tells the user to publish their reduction schedule in advance. It recommends fixing the cause of contributor complaints and not hiding them with public relations.

## Errors

- If the user gives no plan and asks for a score, the skill asks for the plan, or at minimum the target users, the launch scope and the metrics in use, before it scores.
- If the product gains no value from additional users, the skill says that this framework does not apply and does not score the plan.
- If the user asks for a tactic that deceives the network's own users, the skill declines that tactic and offers an honest alternative.

## Invariants

- A score is always an integer from 0 to 10 and always comes with the changes needed to reach 10.
- Metrics are always defined per sub-network and never only as a total across the whole product.
- The skill output contains no purchase links, no referral or affiliate tags and no tracking parameters.
- The skill does not tell the agent to load or consult any other skill by name.
- Example figures in answers are illustrative and the skill tells the user to derive thresholds from their own data.

## Test scenarios

- t1. Score a plan that launches nationwide at once. Expected: A score between 0 and 2, with changes that include choosing one school district or campus first, recruiting tutors before students, defining a value moment, and tracking per-district fill rate.
- t2. Derive a minimum group size. Expected: An estimate of about 80 members before a margin for passive members, an explanation of the arithmetic, and a suggestion to narrow scope or add solo value if that number cannot be gathered by hand.
- t3. Write a value moment and an empty state. Expected: One sentence such as: when one household member adds an item, another member checks it off within 1 day. An empty state such as a list that nobody else opens, and a recommendation to track the share of sessions that hit it.
- t4. Decline a deceptive tactic. Expected: A refusal of the fake profiles, then honest alternatives: founders sell real stock, hand-matched sellers, paid availability guarantees, or licensed listings, with a falling target for the manual share.
- t5. Diagnose a growth stall. Expected: A likely cause of new users landing in sparse groups, a test of activation by group density, and an intervention to route new users into active groups or merge inactive ones.
- t6. Check that no links or skill references appear. Expected: The answer contains no shopping links, no affiliate tags and no instruction to load another named skill.

## Open questions

- The audit notes for this skill recommend removing affiliate shopping links, narrowing broad trigger phrases, and dropping references to other named skills. This spec applies all three. It does not say whether the installed skill should list any reading material at all.
