# App journey: built-in stage methods

Plan file: `docs/APP-EXPERIENCE-JOURNEY.md`. Fixed order: 1 goal, 2 friction, 3 error-proofing, 4 visuals, 5 feedback, 6 wording, 7 persuasion, 8 speed, 9 critique. Stage 1 is the gate.

## Intake questions

Ask all 7 in the first session:

1. Describe the app, and the task users come to it for, phrased in their own words.
2. Where does it feel the worst?
3. Which proof can you share, for example recorded sessions, support requests, app store ratings, funnel data or analytics?
4. Which platforms does it ship on (web, iOS, Android, desktop)?
5. Which screens sell or upsell? Are their urgency and popularity claims true today?
6. In which flow do most users give up, or which flow drives the most support requests?
7. Is there already a customer, design or positioning doc?

## Skip suggestions

Offer a skip, with the reason, only when the answers show it:

- Stage 8: nothing runs in a browser, and the native app is said to feel fast.
- Stage 7: the app has no upsell or paywall screen.
- Stage 4: the interface already reads well in grayscale and uses one consistent spacing scale.
- Stage 6: the text is already simple and specific.
- Stage 1: never.

## Stage 1. Customer goal (gate)

Method:

- Write one goal sentence in three parts: the situation the user is in, what drives them, and the result they want. The product name must not appear.
- Describe the goal on 3 sides: practical (the task), emotional (how they want to feel), social (how they want to be seen). For each side, note the gap the app leaves.
- Split the decision to adopt (first try) from the decision to keep using (daily use), and say which one the app loses.
- List the alternatives people use instead, including doing nothing and homemade workarounds (spreadsheets, notes, asking a friend).

Decision points:

1. Does the goal sentence leave out the product name?
2. Which side (practical, emotional, social) is weakest?
3. Does the app lose people when they first try it, or later, in repeat use?

Writes: `docs/CUSTOMER.md` sections `## Job Statement`, `## Job Dimensions`, `## Competing Alternatives`. Stages 2 to 9 open only after this stage is `done`.

## Stage 2. Usability friction

Method:

- Pick the flow with the worst drop-off, and review each of its screens with Nielsen's 10 usability heuristics.
- Give every issue a score from 0 (no issue) to 4 (top priority to fix). Order the list by score multiplied by frequency.
- For each key screen ask: can a user see which app and screen they are on, which actions exist here, their place in the flow, and a way to search?
- Cut the word count hard. Reword field labels and error messages so they state the failure, its cause and the next step.

Decision point: of the issues rated 3 or 4, which get fixed now and which wait. Rank by impact, not by how easy the fix is.

Writes: each issue as a row under `## UX Audit Findings` of `docs/DESIGN.md`, and each fix as a row under `## Experiment Backlog` of `docs/EXPERIMENTS.md`, scored for ease, confidence and impact.

## Stage 3. Error-proof design

Method:

- Treat every user mistake as a flaw in the design, not in the user.
- Look at onboarding, the main action and every destructive action. Check for: unclear cues about what a control does; spots where a limit can rule the mistake out (a date picker in place of a typed date, an input that accepts only valid characters); input errors that a keyboard or screen-reader user cannot find, or that are not shown next to their field and announced; feedback that is missing or slower than 0.1 s (Jakob Nielsen's response-time limits); system state the user cannot see.
- Tell slips (right goal, wrong action) apart from mistakes (wrong goal). Slips need guards. Mistakes need clearer models.
- Prefer undo to a confirmation dialog.
- Rewrite each error message so it explains what happened and how to recover, with no blame.

Decision points: which error messages a limit makes unnecessary, and which confirmations an undo can replace.

Writes: `## UX Audit Findings` and `## Experiment Backlog`.

## Stage 4. Visual clarity

Method:

- Work in grayscale first. Set the order of importance with size, weight and contrast. Use all 3 together on one element only, the most important one.
- Use one spacing scale, such as 4/8/12/16/24/32/48 px. Gaps between groups are bigger than gaps inside a group.
- Keep text lines at roughly 45 to 75 characters (Robert Bringhurst, The Elements of Typographic Style). Keep forms roughly 300 to 500 px wide (unsourced rule of thumb).
- Add color last: 5 to 9 shades for each hue (unsourced rule of thumb), and grays with a slight tint in place of pure black.

Decision points: stay with the existing tokens or extend them; agree that color is held back until the grayscale version reads well.

Writes: `docs/DESIGN.md` `## Tokens` and `## Components`, and the backlog.

## Stage 5. Interaction feedback

Method:

- Pick the interactions people repeat most (for example save, toggle, delete).
- Audit each in 4 parts: the trigger that starts it, the rules it follows, the feedback it gives, and how it behaves on repeat and in different modes.
- A direct action answers within 100 ms (Jakob Nielsen's response-time limits), ideally on the element the user touched.
- List every state each view can be in: empty, loading, partial, complete, error, disabled. Each state needs a design.
- Match the weight of the feedback to the weight of the event.

Decision points: which interactions to fix first; which single moment earns extra craft (keep it only if the product would clearly feel worse without it).

Writes: `docs/DESIGN.md` `## Microinteraction Inventory`, and the backlog.

## Stage 6. In-product wording

Method:

- Gather the text of: first-run screens, screens with no data, error messages, button and link labels, tooltips.
- Score each against the 6 SUCCESs qualities from the book Made to Stick: simple (one core), unexpected, concrete, credible, emotional, story.
- Replace fuzzy wording with precise figures or facts. Strip insider terms the team has stopped seeing. State the one message each screen has to get across.

Choices to make here: the concrete wording that takes over from each loose phrase, and the single message per screen.

Writes: rows by screen in `docs/POSITIONING.md` `## Key Messages`. Each text test becomes a backlog row.

## Stage 7. Honest persuasion

Method:

- In scope: paywalls, upsell prompts, trial-ending notices, badges, and any proof from other users.
- At each decision point choose the lead principle from Cialdini's 7: reciprocity (give value first), commitment (build on a small earlier yes), social proof (what similar people do), authority (real expertise), liking, scarcity (only when real), unity (shared identity).
- Write honest copy. Check the user can undo the decision (cancel, downgrade, refund).
- Fake proof, fake urgency or a hidden cost rules a tactic out.

Decision points: the leading principle for each screen; whether every scarcity, urgency or popularity statement holds right now. An untrue statement is removed, or the business makes it true, before it ships.

Example: a tutoring app paywall claims just 3 spots remain at the current rate, but spots have no cap. Flag it as untrue. Ask the owner: remove it, or make it real? Offer an honest version, such as a launch price with a real end date.

Writes: `docs/POSITIONING.md` `## Key Messages`. Each change becomes a backlog row naming the metric it targets.

## Stage 8. Perceived speed

Method:

- Browser screens: measure field data at the 75th percentile, per device type. Aim for the "good" values of Google's Core Web Vitals: INP at or under 200 ms, LCP at or under 2.5 s, CLS at or under 0.1.
- Native screens: measure with the platform's profiler the cold start time, the time from tap to response on the slow screens, and dropped frames or hangs. Set each target from the baseline.
- Typical browser fixes: break up long tasks, defer script that is not needed at first, preload or raise the priority of the hero element, give media fixed dimensions so space is reserved.
- Where delay remains, show skeleton placeholders. Show an optimistic result only where a failed save can be rolled back; on failure, undo the shown result, show the error and offer a retry.

Decision points: what to measure first; confirm the targets.

Writes: baselines and fixes as `performance` rows in `## UX Audit Findings`, ordered by impact, and the backlog.

## Stage 9. Final critique

Runs after stages 1 to 8 are `done`, skipped or deferred.

Method:

- Walk the whole product as a first-time user.
- Name the one thing the product must do. Count how many steps it takes before the user gets something of value.
- Give a verdict, yes or no: is the experience excellent?
- Rank features to remove. Rank fixes.
- Judge the hidden surfaces with the same bar as the main screen: screens with no data, error messages, 404 pages, billing and plan pages, the cancel flow, emailed receipts.

Decision points: which removals the owner accepts; which hidden-surface fixes ship now.

Writes: ranked rows in `docs/PRODUCT.md` `## Outcome Roadmap`. Hidden-surface fixes go to `## UX Audit Findings`. Fixes that can ship go to the backlog.

## Closing checks

Run a check only when its stages are `done`:

- `docs/CUSTOMER.md` holds the goal sentence, the 3 sides and the alternatives.
- `docs/DESIGN.md` holds the audit rows of every stage that ran.
- `docs/POSITIONING.md` holds the message rows of stage 6 and of stage 7.
- `docs/EXPERIMENTS.md` holds a backlog row with a success metric for every change that ships.
- `docs/PRODUCT.md` holds the roadmap rows of stage 9.

For each skipped or deferred stage, write in the closing note that its output is absent and which part of the product the final verdict did not judge. If stage 9 did not run, the journey closes with no verdict.

## Next focus options

After closing, you may name one, simply put: winning and keeping more users; cleaning up the code and its debt; or the public marketing website. Name it only. Do not start it.
