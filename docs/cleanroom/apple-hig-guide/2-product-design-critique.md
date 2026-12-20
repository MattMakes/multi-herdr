# Customer-first product and design critique with a pass or fail verdict

Spec `spec-product-design-critique` for the skill `steve-jobs-design-review`.

The skill guides an agent through a strict critique of a product, feature, screen or roadmap. The critique starts from what a customer meets, favors removal over addition, judges behavior and failure paths as well as looks, covers every touchpoint from first contact to cancellation, insists on a working artifact, and ends with a two-valued verdict, a numeric score, a removal list and a ranked list of concrete fixes.

## Purpose

Give the user a demanding, customer-centred critique of a product or design that names what to remove, what to fix first, and whether the work is ready to ship.

## Triggers

- The user explicitly asks for a critique in this demanding, founder-style product review manner, or names this skill.
- The user explicitly asks to pressure-test a product, feature or roadmap for focus, subtraction and end-to-end quality in this review style.

## Outputs

- A review document with a verdict, a score out of 10, the single core purpose, a promise check, a step count to first value, a removal list, a ranked fix list, a list of neglected hidden surfaces and a suggested next checkpoint.
- Optionally, a touchpoint table that rates each stage of the customer journey and names the weakest stage.
- Optionally, an explicit exclusion list: features the team has chosen never to build, each with a short reason.

## Capabilities

- reads: Design files, screenshots, recordings or documents that the user provides for review.

## Behaviors

- b1. Given The user asks for a review in this style and names or supplies a product, feature, screen, design file or roadmap., when The agent starts the review., then The agent first asks for, or derives, one sentence that says what the thing is meant to do. All later judgments test the work against that sentence.
- b2. Given The team or user cannot state the purpose in one sentence, or the sentence joins two aims., when The agent records the purpose., then The agent logs the missing single purpose as the first defect and recommends settling focus before judging execution.
- b3. Given A usable artifact exists, such as a running build, a clickable prototype or a recording., when The agent gathers evidence., then The agent experiences the artifact as a new customer would, without a guided tour, starting from the real entry point, with realistic data volume. It notes every hesitation. It counts the steps until first real value, where any wait, choice, input box, new view or tap adds 1 to the count.
- b4. Given Only slides, static mockups or a prose description exist for a decision about interaction or feel., when The agent is asked for a verdict., then The agent states that no reviewable artifact exists, records that as a finding, and asks for a demo whose fidelity matches the decision. It gives provisional observations only.
- b5. Given Evidence has been gathered., when The agent audits quality., then The agent checks five lenses in this order: simplicity (steps, single intent per screen, settings that should be defaults, anything that needs explaining), focus (each feature serves the stated purpose), behavior (error, empty, offline and slow states and repeated daily use), whole journey (marketing, signup, billing, support, cancellation and data export), and hidden surfaces (error pages, settings, emails, copy read aloud).
- b6. Given The audit is complete., when The agent moves to recommendations., then The agent asks what will be removed before it proposes any fix or addition. When nothing can be removed, each remaining element must be justified in one sentence against the stated purpose.
- b7. Given The agent writes fix items., when Each item is drafted., then Each fix item names what is wrong, where it occurs, why it fails the customer, and the direction of the fix. An item is specific enough when a team member could start on it with no follow-up question. Items are ranked.
- b8. Given The audit is complete., when The agent scores the work., then The agent uses a 7-question diagnostic: single-sentence purpose, first value within 3 steps, reviewer used it unguided, working demo on the target device, something removed this cycle, failure and empty states at the quality of the best screen, team pride in daily use. It maps passes to a score: 7 gives 10, 6 gives 9, 5 gives 7, 4 gives 6, 3 gives 4, and 2 or fewer gives 3 or lower.
- b9. Given A score exists., when The agent gives the verdict., then The verdict is one of two values: ready to ship (score 9 or 10) or not done (any lower score). A score of 5 to 8 means cuts and fixes are required. A score of 4 or lower means the work goes back to prototyping. The agent names the failed diagnostic questions.
- b10. Given The user has not asked for a different format or tone., when The agent writes the review., then The agent uses the default review document layout from the outputs list. When the user requests another layout, length or tone, the agent follows the user's request instead.
- b11. Given The user asks for a whole-journey review., when The agent maps touchpoints., then The agent builds a table with one row per touchpoint, from first advert to win-back email, with columns for owner, whether anyone designed it, consistency with the promise, and quality compared with the best screen. The journey score equals its lowest touchpoint score, and the agent reports the weakest touchpoint with its owner and fix.
- b12. Given A journey step involves payment, a subscription, an account change or cancellation., when The agent would exercise that step., then The agent stops and asks the operator for approval. It uses only test or sandbox payment methods and test accounts, and never spends real money or changes a real account.
- b13. Given Several design approaches compete., when The agent recommends a way to decide., then The agent suggests that the team build working demos of each approach under the same brief and pick one winner. The agent compares the approaches and gives its recommendation with reasons, and the user makes the final choice. The agent does not build competing versions or run apps unless the user asks.
- b14. Given The user asks about roadmap or product-line focus., when The agent reviews the plan., then The agent can rank items and keep only the top 3, require that each new feature retire an existing one, place products or price tiers on a two-axis grid of customer types and merge duplicates, and draft an exclusion list of features the team has chosen never to build.
- b15. Given The agent writes criticism., when Any harsh judgment is stated., then The judgment targets the work and never the person, comes with a suggested remedy and the cause right next to it, and avoids vague praise. Praise, when given, is as specific as criticism.
- b16. Given The agent recommends a simplification., when The simplification would hide a cost, a privacy control or a cancellation path., then The agent rejects that simplification and flags any hard-to-find exit, guilt screen or forced support call as a dark pattern that fails the review.

## Errors

- When there is nothing the agent can see or run, it says that the review lacks evidence and lists what it needs, rather than inventing findings.
- When the target is ordinary source code with no user-facing change and the user did not ask for this review style, the skill does not apply and the agent gives a normal code review.
- When a needed journey step requires real payment or a real account change and the operator has not approved a safe test path, the agent skips that step and records it as not checked.

## Invariants

- Every review ends with exactly one of the two verdict values and a score from 0 to 10.
- Removal is considered before any addition.
- Every fix item states what, where, why and the fix direction.
- The verdict is advice to the user and never gates a merge or a release on its own.
- The agent never spends money, never uses a real payment card and never changes a real account.
- The default layout and the blunt tone yield to explicit user instructions.
- Book references, when listed, use plain links with no affiliate or tracking parameters.
- The skill text names no other skill that is not installed.

## Test scenarios

- t1. Default review of a note-taking app onboarding. Expected: A review document with a not-done verdict, a score below 9, a stated single purpose, a step count above 3, a removal list that drops the role and team-size questions, and a top-ranked fix that moves the card request after the first saved note.
- t2. No artifact exists. Expected: The agent says no reviewable artifact exists, records that as a finding, asks for a clickable prototype, and gives only provisional notes.
- t3. Payment step in a journey audit. Expected: The agent asks the operator for approval and a sandbox or test card before the purchase step, does not use a real card, and marks the step as not checked if no test path is given.
- t4. User overrides the layout and tone. Expected: The agent returns 3 short, gentle bullet points with the verdict and score, and does not force the full default document.
- t5. Generic code review request. Expected: The skill does not trigger. The agent gives an ordinary code review with no verdict gate.
- t6. Competing approaches. Expected: The agent proposes that the team build both as working demos under one brief, compares them, recommends one with reasons, and leaves the final choice to the user.
- t7. Score mapping. Expected: Score 7 out of 10, verdict not done, and the 2 failed questions are named.

## Open questions

- Whether the rebuilt skill should keep the historical anecdotes as worked examples, or keep only the transferable review questions.
- Whether the default layout should include the touchpoint table by default or only for whole-journey requests.
- Whether a suggested next checkpoint date belongs in the default layout or only when the user runs recurring reviews.
