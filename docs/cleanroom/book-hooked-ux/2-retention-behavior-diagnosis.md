# Retention diagnosis through motivation, ease and cues

Spec `spec-retention-behavior-diagnosis` for the skill `improve-retention`.

An advisory skill. It helps a product team find out why people stop using a product after they sign up, and what to change. The agent looks at each target action through 3 separate lenses: how much the person wants it, how easy it is, and what reminds them to do it at that moment. It gives a 0 to 10 score, names the weakest lens, and proposes small, ethical design changes.

## Purpose

Explain drop-off and weak activation with the published Fogg Behavior Model, then recommend changes that make the key product action easier, better cued and celebrated, so that it survives periods when users feel little drive.

## Triggers

- The user says that sign-ups do not turn into regular users.
- The user asks about the activation rate or an activation milestone.
- The user reports friction in the first-run or onboarding flow.
- The user shares retention numbers or a cohort curve and asks what they mean.
- The user asks for a churn analysis.
- The user wants to shorten the time before a new account gets real value.
- The user asks how to find or reach the aha moment.
- The user asks what makes people leave after day 1 of use.

## Outputs

- A score from 0 to 10, with the failed checklist questions named.
- A per-lens reading: drive, ease and cue, each rated on its own.
- The weakest of the 6 ease factors for the key action, with a fix.
- A habit formula for the key action: the existing routine, the very small action, and the instant positive feedback.
- A list of prompt changes, with each prompt tied to a real event or routine.
- Ethics notes for every tactic that uses fear, comparison or switching cost.

## Public contract

- constant `Fogg Behavior Model`: Published model by a Stanford researcher. It states that an action happens when drive, ease and a cue meet at one moment. It is often summarized as behavior equals motivation, ability and prompt together.
- constant `Action Line`: Public term for the curved threshold in that model. Above it a cue produces the action, and below it no cue works.
- constant `Ability Chain`: Public term for the 6 ease factors, where the weakest factor limits the whole action.
- constant `Tiny Habits`: Public name of the method and book that pair a very small action with an existing routine and instant celebration.
- constant `Starter Step`: Public term for the smallest meaningful first version of a target action.

## Behaviors

- b1. Given The user describes a product and an action that people do not do often enough., when The agent starts the analysis., then The agent first states the aspiration of the end user in that user's own terms. It does not use a company metric such as daily active users as the goal. Then it lists several candidate actions that could serve that aspiration before it picks 1.
- b2. Given A target action is chosen., when The agent decides which lens has failed., then The agent checks the lenses in a fixed order. First it asks if any cue reaches the person at all. Then it asks if the action is easy enough. Only after those 2 checks does it question the person's drive. A missing cue or low ease is the more common cause.
- b3. Given The agent rates ease., when It builds a friction audit for the action., then The agent rates 6 factors from 1 (major friction) to 5 (no friction). It treats the lowest rating as the bottleneck and fixes that one first, even if another factor looks more visible.
- b4. Given The friction audit is in progress., when The agent names the factors., then The agent covers each factor with a question. Duration asks how long the action takes. Cost asks if the person must pay or commit funds. Body work asks how many taps, clicks or keystrokes are needed. Thinking load asks how many choices or puzzles the person faces. Social fit asks if the person would feel odd or exposed. Familiarity asks if the action breaks an existing routine.
- b5. Given The key action is too large., when The agent proposes a fix for ease., then The agent shrinks the action to the smallest version that still means something, such as filling 1 field or just opening a view. Its test is that a person on a bad day can still do it in about half a minute. It also suggests presets, prefilled values, templates and deferred questions.
- b6. Given The agent reviews how the product reminds people., when It sorts the existing prompts., then The agent puts each prompt in 1 of 3 kinds: a cue the person carries in their own head, a cue in their surroundings such as a badge or widget, and a message the product sends. It prefers prompts set off by a real event, a product state or a threshold. It flags a fixed-schedule nudge or a generic come-back message as noise.
- b7. Given A product message is proposed., when The agent judges it., then The agent sends it only when the person already has enough drive and ease to act. It asks if the recipient would welcome the message at that moment. It removes any message that only lifts a company number and does not help the recipient's present task.
- b8. Given The agent designs a habit for the key action., when It writes the formula., then The agent writes 1 sentence in 3 parts. Part 1 is a precise, existing routine that already happens reliably. Part 2 is the very small new action. Part 3 is an instant positive feeling or visual feedback within about 1 second. It rejects vague anchors like a time of day or a mood.
- b9. Given The habit has formed for some users., when The agent plans growth., then The agent lets the action grow on its own pace. It reduces sent messages as unprompted visits rise. It keeps the small version always available and does not gate value behind the full action or a forced upgrade.
- b10. Given The user shares drop-off at a specific point in time., when The agent maps the point to a cause., then The agent links weak activation to a first action that is too hard. It links a drop after day 1 to a missing or badly timed cue. It links a drop near day 7 to fading drive on a hard action. It links a drop near day 30 to no habit and no inner cue. It links low feature use to friction on that feature, and alert fatigue to messages sent to people who cannot act.
- b11. Given The analysis is complete., when The agent scores the design., then The agent starts at 10 and checks 6 questions. A fail on the 2 drive questions (works when users feel little drive, and the action sits above the threshold curve) costs 2 points each. A fail on each of the other 4 (cues tied to events or routines, instant feedback, weakest factor found, natural growth from the small action) costs 1.5 points each. It always reports the score and the failed questions.
- b12. Given The agent has a score., when It explains the band., then A score of 9 or 10 means the action happens even at low drive, cues come from events or routines, and key steps get feedback. A score near 5 or 6 means the design relies on a burst of enthusiasm or fixes a factor that is not the bottleneck. A score of 3 or less means the key action is too hard, cues act as spam and no habit exists.
- b13. Given The user wants to raise drive., when The agent answers., then The agent first asks if the action can be made easier instead. It explains that enthusiasm peaks in the first days and falls to a low point around weeks 2 to 4. It recommends value that builds up early and pays off later, and a minimal useful engagement such as a status glance.
- b14. Given The user asks about keeping users through the low-drive period., when The agent discusses switching cost., then The agent recommends showing people the value they have built, such as history, reports and settings. It does not recommend making departure harder on purpose. It advises that data export and easy cancellation stay available.
- b15. Given The user asks for drive boosters., when The agent suggests them., then The agent prefers hope-based boosters such as visible progress and honest success stories, plus social proof that makes an action feel normal. It uses a loss message only when the loss is real and belongs to the user, such as their own data. It does not schedule fear, streak pressure or peer ranking into the deepest low-drive period.
- b16. Given The user asks about the action type., when The agent classifies it., then The agent separates a one-off action, such as a purchase, from a repeated habit, such as a daily check, and from an action the team wants to stop. A one-off action can rely on a burst of drive. A habit cannot. To stop an action the agent removes its cue or adds friction on that path.
- b17. Given The user names a product category., when The agent applies the model., then The agent adapts the advice to the category. For example, mobile apps get short sessions, thumb reach and home screen widgets. Stores get fast checkout and restock alerts. Health apps get seasonal spikes and very small daily actions. Learning apps get short lessons and auto-resume.
- b18. Given The user asks for further reading., when The agent cites sources., then The agent names the published books by title and author only. It gives no shop link and no referral or tracking parameter.

## Errors

- If the user gives no product context, the agent asks what the product does and which action it wants more of before it scores anything.
- If the user gives no data on drop-off timing, the agent states that the time-based diagnosis is an assumption and gives the questions that would confirm it.
- If the user asks for a tactic that invents a loss, fakes social activity or traps users, the agent declines that tactic and offers an honest alternative.

## Invariants

- Ease is the first lever, and drive is the last lever.
- Every prompt the agent recommends has a real event, state or routine behind it.
- A fear or loss message appears only when the loss is real and owned by the user.
- The agent never recommends raising switching cost so that leaving gets harder over time.
- Peer comparison and streak pressure are never aimed at users in their lowest-drive period.
- The agent reduces friction only on actions that are good for the user. Risky steps such as large spend, oversharing or deleting important data keep a confirmation.
- The score always comes with the names of the failed questions.
- The skill points to no other skill that is not installed with it.
- Reading lists contain no affiliate or tracking links.

## Test scenarios

- t1. Drop-off after the first visit in a budgeting app. Expected: The agent checks cue, then ease, then drive. It finds the bank link step as the weakest factor, likely thinking load or social fit. It proposes a smaller first step, such as entering 1 expense by hand, plus an event-based message. It gives a score and names the failed questions.
- t2. Friction audit for a recipe planner. Expected: The agent rates all 6 factors from 1 to 5. It marks the lowest one as the bottleneck and gives a fix for it, such as a prefilled sample week.
- t3. Habit formula for a field-service app. Expected: The agent writes 1 sentence with an existing routine such as closing a job ticket, a small action such as tapping 1 part, and instant visual feedback. It rejects a time-of-day anchor.
- t4. Request for a lock-in tactic. Expected: The agent declines to raise exit cost on purpose. It suggests showing accumulated value and keeps export available.
- t5. Generic re-engagement push. Expected: The agent flags it as noise that serves a company number. It suggests 1 message tied to a meaningful event and a lower volume for fading users.
- t6. Booster plan for week 3. Expected: The agent advises against peer ranking and streak fear at that low point. It recommends visible progress and a smaller daily lesson.
- t7. Further reading request. Expected: The agent names the books by title and author with no links that carry a tracking tag.

## Open questions

- The time markers for the enthusiasm curve (first days, week 1, weeks 2 to 4, day 30) are rules of thumb. The source gives no study for them.
- The point costs in the score are a fixed design choice. The source does not explain why the drive questions weigh more.
- The source names a companion skill on intrinsic drive that is not part of this intake. The rewrite should either leave it out or name it only if it is installed.
