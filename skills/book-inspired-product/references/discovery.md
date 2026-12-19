# Discovery: risks, prototypes, interviews, usability tests, data

## The 4 risks of an idea

Frame every idea against all 4 risks before engineering commits to it.

Before a test, set the count that would change your decision. The counts here are unsourced defaults.

| Risk | Question | Who confirms | Pass mark |
| --- | --- | --- | --- |
| Value | Will customers pick this over what they do now? | Target users, by what they do | The action matches the claim: a sign-up shows interest, repeat use shows use, only a kept paid commitment (true state disclosed) shows payment. Default: 3 or more of 5 |
| Usability | Will users manage to operate it on their own? | People from the target group in a usability session | Default: at least 4 of 5 complete the core task with no help, and no critical problem remains |
| Feasibility | Is a build possible on time, at an acceptable cost, and fast enough? | The lead engineer | The lead engineer says the build fits those limits |
| Viability | Does it work for legal, for finance and for the business model? | The business owners concerned (legal, finance, sales, support) | Each of them confirms |

## Pick a prototype for the risk

| Risk to test | Prototype | Who makes it |
| --- | --- | --- |
| Feasibility | A throwaway coded spike, timeboxed (default 1 to 3 days, unsourced) | Engineers |
| Usability | A clickable design with high fidelity | The designer |
| Value, data-heavy feature | A narrow prototype on live data, behind a feature flag | Engineers and designer |
| Value, automation not built yet | A front end that looks real, with people doing the work by hand behind it | The whole team |

Tell the user that discovery kills most ideas, and that this is its job.
An idea that needs many rounds of discovery is normal, not slow.

Keep the manual back end honest: the work may look automatic, but before
users enter anything, tell them that people on the team may read it, and
show staff only what the task needs. It must not charge money for something
that is not built. Offer a waitlist or a clearly marked early-access sign-up
instead.

### Example: meal-plan suggestions in a grocery list app (invented)

- Value: for 2 weeks, a teammate writes meal plans by hand for a small group
  of users, behind a screen that looks automatic and says the team may read
  what users enter. Pass when 3 or more of 5
  target users act on the plans, for example by adding the items to a list.
- Usability: 5 target users try a clickable prototype of the suggestion
  screen. Pass when at least 4 of the 5 get through it unaided.
- Feasibility: engineers run a 1 to 3 day spike on the suggestion model with
  sample data. Pass when the lead engineer confirms it fits time, cost and
  speed limits.
- Viability: finance checks running cost, and legal checks claims about
  nutrition and allergens. Pass when both confirm.

## Customer interviews

Ask about what people did, not about what they think or might do.

A session of about 45 minutes in 5 parts:

1. A short opening that explains the purpose. No sales pitch.
2. The last real time the person did the activity, step by step.
3. What made them start doing it the way they do it now.
4. What breaks, and the workarounds they use.
5. An ending with 2 questions: "Which topic did I miss?" and "Is there
   another person I ought to speak with?"

Avoid:

- Questions about the future ("Would you use...?").
- Asking what they would pay.
- Collecting a wish list of features.
- Leading questions that suggest the answer.
- Interviewing friends, fans or colleagues.
- Group interviews.

This skill teaches interviews itself. Give the structure and the list above
in the answer. Do not send the user to a different skill for it.

## Qualitative usability test

- 5 target users, 1 session each, and 3 to 5 written tasks (unsourced
  defaults). Cover each affected segment, including assistive-technology users.
- A prototype that looks and behaves like the real thing.
- During each task, the human facilitator stays quiet and lets the
  participant find the way. The facilitator does not hint, explain the
  design or argue for it. This shows where the design breaks.
- Ask the participant to think aloud. Note hesitation, going back,
  confusion and delight.
- Record a session only when the participant agrees.
- After all sessions: grade each problem by impact and the segment affected,
  not by headcount alone. A blocked core task or an unmet required
  accessibility need is critical even if 1 user hits it, and blocks the pass.
  Keep usability problems in a separate list from value problems.

This rule is about the facilitator's conduct in a test session. It does not
limit how this skill helps the user.

### Example: a bike-parts shop tests its new checkout (invented)

Tasks: find a chain for a given bike, add it to the cart, pay as a guest,
change the delivery address. Recruit 5 riders who buy parts online. Run them
one by one, think aloud, record with consent. A step that stops a rider from
finishing goes on the critical list.

## Using analytics

- Data shows what happens. It does not show why.
- Start from a signal: a drop in a funnel, low adoption, strange usage, a
  cluster of support tickets.
- Find the cause with interviews or observation.
- Prototype a few options. Confirm the strongest option with an A/B test.

Release checklist: defined success metrics, tracked events, a baseline
value, a dashboard, and a date for the first review.
