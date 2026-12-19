# Opportunity solution tree

## Shape

The tree has 4 levels, top to bottom:

1. **Outcome**: the one result the team is asked to move.
2. **Needs**: customer pain points, needs and desires. Each sits under the
   outcome, and big ones split into smaller, sharper children.
3. **Solutions**: candidate ideas, each under the need it serves.
4. **Experiments**: small tests, each under the solution it checks.

Draw it as a nested list or a text diagram:

```
Outcome: weekly report usage 30% -> 45% by end of Q3
- Need: "I cannot tell which numbers changed since last week"
  - Need: "I only notice a drop after my manager asks about it"
    - Solution: change alerts
      - Test: honest "coming soon" alert toggle, count opt-ins
    - Solution: weekly digest
    - Solution: highlight changed cells
```

## Check the outcome first

Accept an outcome only when it:

- is a metric that shifts when this team changes what the product does,
- has a target date or a review rhythm,
- is good for the customer as well as the business.

Reject and explain:

- A solution posing as an outcome, such as "ship the new dashboard by
  March". Say it is a deliverable, and ask for the customer behavior the
  dashboard should change, where it stands now, where it should get to, and by when. Example
  answer: weekly active report usage goes from 30% to 45% by the end of the
  quarter.
- A result outside product control, such as "close more deals". Ask which
  customer behavior inside the product drives it.

## Build the needs level

- Each entry states a customer pain in their words and names no fix.
- Break a broad need down into narrower children, level by level, until one is
  small enough to generate ideas for.
- Ask whether each need came out of interviews or out of a team
  brainstorm. Mark brainstormed ones as hypotheses.
- Never select or phrase needs to justify a solution the team picked in
  advance.

## Reframe solution-shaped items

An item on the needs level can be a feature, a feature request in disguise,
or a vague internal goal. For each one:

1. Say which kind it is.
2. Ask "why would a customer want that?" until a need appears.
3. Rewrite it in the customer's voice.

Example, a recipe app:

| Item | Kind | Customer-voice need |
| --- | --- | --- |
| "add a shopping list export" | feature | "I forget ingredients once I am at the shop" |
| "users want a smartwatch app" | disguised request | "my fingers are covered in dough, so I cannot scroll to the following instruction" |
| "make it faster" | vague goal | "the page stalls while I cook, so I lose my place" |

Then ask whether each of these came from interviews.

A request for filters turns into something like "it takes me ages to locate what I want".

## Solutions

For each need the team chooses, ask for 3 or more distinct solutions before
anyone commits. Several ideas side by side protect the team from fixating on its first idea.

To compare solutions for one need, weigh reach, impact, confidence (how much
evidence exists) and effort. Use these to steer a trade-off talk. Say
plainly that this is an aid to the conversation and not a formula that
decides.

## Review an existing tree

Look for 4 failure shapes and give the fix:

| Failure | Fix |
| --- | --- |
| No needs level: the outcome leads straight to solutions | Add needs from recent interviews between outcome and solutions |
| The needs level holds feature requests | Reframe each one as above |
| No dated evidence or review in 2 weeks or more (default, unsourced) | Add each interview's needs right after the interview, and review the tree weekly |
| Items in the current sprint map to no node | Place each sprint item under a need, or question why it is in the sprint |

A tree in good shape shows these traits:

- recent evidence is dated onto it, or a dated review records why it stays,
- the team can say why the current focus was chosen,
- solutions get tested before they get built,
- a stakeholder can read the strategy off the tree.
