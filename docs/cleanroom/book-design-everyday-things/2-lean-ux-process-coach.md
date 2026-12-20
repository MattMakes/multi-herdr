# Lean UX process coach

Spec `spec-lean-ux-process-coach` for the skill `lean-ux`.

A guidance skill that helps a product team replace heavy design documents with explicit assumptions, testable predictions, small experiments, whole-team design sessions, frequent user research and behavior-based success measures. It scores a team's process on an 8-question checklist and gives a fix for each failed question.

## Purpose

Coach a product team to run UX work as a learning loop: state assumptions, rank them by risk and uncertainty, turn the riskiest into testable predictions with success criteria fixed in advance, test each with the cheapest experiment that can answer it, design as a cross-functional team, and judge success by change in user behavior.

## Triggers

- The user asks how to apply lean UX practice to a product or a team.
- The user wants to write a design hypothesis or a hypothesis-based user story.
- The user wants to map, rank or test product assumptions.
- The user wants to pick or design a small UX experiment or prototype test.
- The user wants to plan or run a cross-functional sketching workshop.
- The user wants to reduce the amount of design documentation a team produces.
- The user wants to fit discovery and research work into agile sprints.
- The user wants outcome metrics instead of delivery counts for UX work.
- The user asks for an assessment of a UX process, design plan or team workflow.

## Outputs

- A process score out of 10 with the failed checklist questions and 1 fix for each.
- Hypothesis statements with persona, behavior, expected result, enabling change, metric, target and time box.
- A ranked assumption list placed in 4 risk and uncertainty groups.
- An experiment recommendation with type, sample size, success and failure thresholds and duration.
- A facilitation plan for a timed team sketching workshop.
- Outcome metric proposals that pair a fast-moving predictor with a slow confirming result.
- A sprint structure that runs discovery 1 sprint ahead of delivery.

## Behaviors

- b1. Given The user supplies a UX process, design plan or team workflow for assessment., when The skill scores it., then The skill checks 8 yes-or-no questions: assumptions are written down; a testable prediction exists; the experiment uses the lowest fidelity that can answer the question; the whole team takes part in design; user research occurs every sprint; success is measured as behavior change; discovery work flows into the sprint process; the team can name a prediction it recently disproved. Each yes adds 1.25 points to a maximum of 10. The skill states the score, lists each failed question, and gives 1 concrete fix for each.
- b2. Given A score is computed., when The skill reports it., then The skill places the score in a band. 9 to 10 means a mature learning practice. 5 to 6 means predictions exist but criteria are vague or fidelity is too high, and design or research is partly isolated. 3 or lower means heavy documents, untested assumptions and counting of shipped items with no experiment record.
- b3. Given The team starts a new initiative., when The user asks for help with assumptions., then The skill asks the team to list assumptions together, 1 per note, and to split them into business assumptions (revenue, market size, cost, channel, advantage) and user assumptions (identity, need, current behavior, motivation, barriers). It ranks each by risk (damage if wrong) and uncertainty (lack of evidence). High risk and high uncertainty is tested first. Low risk and high uncertainty is watched. High risk and low uncertainty gets safeguards. Low risk and low uncertainty is not worked on. The skill picks the 3 most damaging items from the test-first group.
- b4. Given An assumption is selected for testing., when The skill writes a hypothesis., then The hypothesis names 4 parts: the expected measurable result, the target user group, the behavior that the users must show, and the design change that makes the behavior possible. The skill adds 1 primary metric, a numeric target, a pass threshold and a fail threshold, an experiment type, a time box and an owner. The skill sets all thresholds before the experiment runs.
- b5. Given A hypothesis has several unknowns, needs too much to build, or causes disagreement about which part is riskiest., when The skill decomposes it., then The skill splits it into sub-hypotheses that each isolate 1 variable and can be tested in 1 to 2 weeks. If all sub-hypotheses pass, the team builds the full change. If some fail, the team redesigns the failed parts and tests again. If all fail, the team changes direction.
- b6. Given A hypothesis needs an experiment., when The skill recommends one., then The skill matches the question to the cheapest experiment that answers it, in rising order of cost and confidence: hand-drawn screens for flow and concept; a clickable mockup for task completion; manual delivery of the service by people to test real value; a working front end with a hidden human operator to test an automated feature; a single promotional page with a sign-up action to test demand; a split test of live variants to compare designs at scale. The skill moves to a higher level only when the lower level cannot give enough confidence. For each type the skill states when not to use it.
- b7. Given An experiment is selected., when The skill sizes it., then The skill recommends about 5 participants for a qualitative usability test, 20 or more for a survey or preference test, and 1000 or more users for each variant of a split test. The skill advises against a split test when traffic is lower than that.
- b8. Given The team wants to design together., when The skill plans a sketching workshop., then The skill gives a 60 to 90 minute timed agenda: a 5 minute problem framing, a 10 minute individual sketch round where each person draws 6 to 8 ideas, short presentations with critique, a 10 minute pair round that merges ideas, a second critique, and a 10 minute team round that picks 1 direction to prototype. Everyone sketches, including engineers, analysts, testers and stakeholders. The skill sets these rules: strict time limits, paper over laptops, critique of ideas and not people, a small fixed number of votes per person, and a photo of the result as the record. A named designer merges the input into 1 design. The team does not vote on visual details.
- b9. Given The team works remotely., when The skill adapts the workshop., then The skill adds about 50 percent more time to each phase, uses separate rooms for pair rounds, sets an explicit speaking order, sends the problem and context 24 hours before, and sends a 3-point summary within 1 hour after.
- b10. Given The team plans to produce a design document., when The skill evaluates the need., then The skill asks who needs the information, whether anyone will read it, what the smallest artifact is that carries the decision, and whether the artifact is for communication or for approval. It recommends the smallest sufficient artifact, for example a whiteboard photo, a 1-page provisional persona, a short highlight video of test sessions with 3 findings, or a shared prototype.
- b11. Given The team uses agile sprints., when The skill integrates UX work., then The skill runs a discovery track exactly 1 sprint ahead of a delivery track. Only designs that passed their experiment enter the delivery backlog. Failed designs are discarded, redirected or retested. Each user story carries a hypothesis, a success metric and a note on how discovery tested it, next to its acceptance criteria. The skill warns against a design-only phase before engineering starts and against a discovery lead of more than 1 sprint.
- b12. Given The team manages a backlog., when The skill structures it., then The skill uses columns for assumptions, hypotheses, in-test, passed, failed and in-delivery. At grooming the team decides to redirect or drop each failed hypothesis, re-ranks assumptions with new evidence, estimates experiment effort instead of feature effort, and removes or re-ranks any item untested for 3 sprints.
- b13. Given The team needs a definition of done for UX work., when The skill defines it., then A feature is done when its hypothesis passed, at least 5 users tested the design, the success metric is named, analytics measure it, engineering quality checks pass, the feature is deployed, and a review plan exists. After launch the team checks analytics on day 1, compares early data to the target in week 1, interviews 3 users in week 2, and reports pass, fail or inconclusive at sprint end.
- b14. Given The team needs success measures., when The skill proposes metrics., then The skill separates outputs (things shipped) from outcomes (measured behavior change). It pairs each slow confirming result, such as revenue or churn, with a fast predictor, such as activation or task completion, and targets the predictor in experiments. It can group metrics into 5 categories: satisfaction, engagement, adoption, retention and task success. It picks 1 primary metric per hypothesis and checks that the metric is measurable, attributable to the change, visible within the time box, able to change the next decision, and predictive.
- b15. Given The user proposes a metric., when The metric only increases, does not inform a decision, is not tied to an experiment, or only looks good in a presentation., then The skill names it a vanity metric and proposes a decision-ready alternative, for example monthly active users instead of total sign-ups, or hypotheses passed per sprint instead of story points.
- b16. Given The team writes objectives and key results for UX., when The skill drafts them., then Each key result states a behavior change from a baseline to a target. The skill does not use delivery dates or feature counts as key results. It limits each objective to 3 key results.
- b17. Given The team wants to track learning., when The skill sets up records., then The skill keeps a hypothesis log with id, statement, status, experiment, metric, target, actual result and decision. It updates active items weekly, counts passed and failed items at each sprint boundary, and reviews which assumption categories fail most often each quarter. It recommends a team dashboard with active hypotheses, 3 to 5 outcome metrics, 2 to 3 predictors, the last 5 experiments and a list of open questions.
- b18. Given The user asks for a worked example., when The skill illustrates the method., then The skill describes a short composite scenario of its own for the requested setting, such as an enterprise product team, a startup with limited funds, a design agency or an internal tools team. The scenario shows the assumptions, the experiments, the decisions and before-and-after outcome numbers. The skill labels the scenario as invented.

## Errors

- If the user gives a hypothesis without a metric or thresholds, the skill marks it as not testable and asks for the metric, the target and the pass and fail thresholds.
- If the user chooses success criteria after the experiment, the skill warns that the result is not valid evidence and asks for pre-set criteria next time.
- If the proposed experiment has more fidelity than the question needs, the skill recommends a cheaper experiment.
- If a split test has fewer than about 1000 users per variant, the skill recommends a qualitative test instead.
- If the outcome is vague, such as a general wish to improve the experience, the skill asks for a specific measurable behavior and a numeric target.
- If the input is not about a UX process, design plan or team workflow, the skill does not score it.

## Invariants

- Every score report states the score, each failed question and 1 fix per failed question.
- Success criteria are fixed before an experiment runs.
- The skill always prefers the lowest-fidelity experiment that can answer the question.
- The skill measures success as behavior change, not as delivered items.
- The skill treats accessibility, security and legal compliance as fixed requirements and never as assumptions to test.
- A demand test or a placeholder feature must tell participants that it is a test and must let them opt out.
- Research requires informed consent, and participants can withdraw.
- A collaborative session ends with a designer who merges the input. It does not end with a committee vote on visual details.
- Assumptions are honest. If leadership already fixed a direction, the skill states that constraint instead of presenting it as open to test.
- The skill gives no shopping links, affiliate links or other monetized links.
- The skill does not tell the agent to search for, fetch or load any other named skill.
- The skill description states its scope in neutral words and does not list extra activation phrases.

## Test scenarios

- t1. Score a team process with 5 of 8 checklist questions answered yes. Expected: Score 6.25 out of 10. The failed questions are whole-team design, outcome measures and discovery flow into sprints. Each failed question has 1 fix.
- t2. Turn an assumption into a complete hypothesis. Expected: A hypothesis that names the expected result (for example, late returns drop by 25 percent), the group (members with 1 or more loans), the behavior (they renew or return before the due date), and the change (a reminder message 2 days before the due date). It adds a primary metric, pass and fail thresholds, an experiment type and a time box of 2 weeks or less.
- t3. Rank 4 assumptions. Expected: A goes to test first (high risk, high uncertainty). C goes to safeguards if load evidence exists (high risk, low uncertainty). D goes to watch (low risk, high uncertainty). B goes to no action (low risk, low uncertainty). A becomes a hypothesis.
- t4. Recommend an experiment for a demand question. Expected: A single promotional page with a sign-up action and a disclosure that the service is not yet available. A success threshold, for example 5 percent sign-up from 400 visitors, set before launch. Follow-up interviews with people who sign up.
- t5. Refuse an underpowered split test. Expected: The skill states that the traffic is too low for a reliable split test and recommends a first-click test or a 5-user prototype test.
- t6. Flag a vanity metric. Expected: The skill names the metric as vanity and proposes day-7 retention or activation rate with a baseline and a target.
- t7. Plan a remote sketching workshop. Expected: A timed agenda with individual sketching, critique, pair merging and team selection, about 50 percent longer than in person. Separate rooms for pairs, a set speaking order, pre-reading sent 24 hours before, a 3-point summary within 1 hour after, and 1 designer who merges the result.
- t8. Write a hypothesis-based user story. Expected: A user story with the standard role, want and benefit, plus a hypothesis, a success metric with amount and time frame, a note on how discovery tested it, and acceptance criteria.
- t9. Check that no monetized links appear. Expected: The response gives no shopping or affiliate links. It can name general topics to study.

## Open questions

- The mitigation plan has no supply-chain or opaque-content entry for this skill, so replace_or_remove is empty. The 3 rewrite and remove entries for this skill (monetized reading links, pointers to absent skills, a widened description) are covered as invariants.
- The source splits guidance into a main file and 6 reference topics: hypothesis canvas, experiment patterns, outcome metrics, collaborative design, agile integration and worked examples. The writer decides whether the rebuild keeps that split.
- The source scoring gives 1.25 points per yes. The source does not define a band for scores of 4, 7 or 8. The writer decides how to label those scores.
