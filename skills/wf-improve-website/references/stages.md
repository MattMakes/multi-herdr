# Core stage methods

Each stage lists its method, its decision points and the document sections
it owns. Section names refer to the skeletons in `documents.md`.

## Stage 1: Visitor research (gate)

Effort: medium to large. Owns: WEBSITE `Objections and Counters`,
METRICS `Funnel` and `Main Metric`, EXPERIMENTS `Idea Backlog`.

Method:

1. Map the funnel. List each step from arrival to the target action, with
   a row id (`F1`, `F2`, ...) that never changes. For each step, note the
   visits, the share that moves on, and the source of the number
   (analytics, estimate, assumption).
2. Find the weak steps. Mark steps with many visitors and a low pass-on
   rate. Mark steps that should exist but do not (for example, no pricing
   page, no proof near the form).
3. Fix one target action per page. Every other call to action on that page
   is a candidate for removal or for a quieter style.
4. Collect objections in five groups: trust, price, fit, timing, effort.
   Quote visitors in their own words wherever a source exists (survey,
   interview, review, support mail, chat log). Write one counter for each
   objection: the content, proof or change that answers it. Give each
   objection a row id (`O1`, `O2`, ...). Later stages cite these ids.
5. Turn findings into ideas. Give each idea a 1 to 10 score on impact,
   on confidence and on ease. Rank ideas by the mean of the three. Each idea cites its
   objection or funnel row id.

Evidence quality: mark each finding as `observed` (from real visitor data)
or `assumed`. With no visitor data at all, every objection is `assumed`
and the stage goes to `awaiting-evidence` once the rest is drafted.

Decision points:

- The one action for each page, and which secondary calls to action
  are dropped.
- Attack the weak step that costs most, or add a missing step first.
- At low traffic: accept qualitative and heuristic evidence in place of
  split tests.

When stage 1 is `done`, stages 2 to 8 open.

## Stage 2: Usability review

Effort: medium. Owns: WEBSITE `Audit Issues`, DESIGN `Usability Issues`.

Method: walk the in-scope pages against Nielsen's ten usability
heuristics:

1. Visibility of system status.
2. Match between the system and the real world.
3. User control and freedom.
4. Consistency and standards.
5. Error prevention.
6. Recognition rather than recall.
7. Flexibility and efficiency of use.
8. Aesthetic and minimalist design.
9. Help users recognize, diagnose and recover from errors.
10. Help and documentation.

Rate each issue 0 to 4 (0 not a problem, 1 cosmetic, 2 minor, 3 major,
4 catastrophe). Base the rating on three things: how often visitors meet
it, how badly it blocks them, and whether it keeps coming back once known.

Also check:

- Every inner page shows which site it belongs to, which page this is,
  where the visitor can go next and how to search (when the site has
  enough content to need search).
- Copy: delete words that do no work. Aim to cut about half of the text
  on pages meant for scanning (Steve Krug, Don't Make Me Think).
- Icon-only menus with no visible label are flagged.

Rank fixes by severity. Ease does not change the order. Each issue cites a stage 1 row id.

Decision point: which issues rated 3 or 4 get fixed now, and which are
held for later.

## Stage 3: Visual hierarchy

Effort: medium. Owns: DESIGN `Tokens` and `Components`.

Method:

1. Grayscale first. Judge the layout with color removed. Use size, weight
   and contrast so that one element per screen is clearly the focal
   point, normally the target action from stage 1.
2. Spacing. Pick a fixed scale (for example 4, 8, 12, 16, 24, 32, 48, 64
   px) and use only its values. Space between groups is always larger
   than space within a group.
3. Measure. Keep text blocks about 45 to 75 characters wide (Robert
   Bringhurst, The Elements of Typographic Style).
4. Color last. Give each hue a ramp of several shades (5 to 9, an
   unsourced rule of thumb). Use grays
   with a slight tint of the brand hue rather than neutral gray or pure
   black.

Decision points:

- Stay with the existing design system, or extend it with new tokens.
- Agree that color is added only after the grayscale layout works.

## Stage 4: Readable type

Effort: small to medium. Owns: DESIGN `Type`, METRICS `Speed Baselines`
(font budget row only).

Targets (the sizes, line heights and font budget are unsourced rules of
thumb; the line length band is from Bringhurst):

- Body text at least 16 px. Long-read pages at least 18 px.
- Line length near 66 characters, inside a 45 to 75 character band.
- Line height: body text 1.5-1.7, headings 1.1-1.25.
- Sizes from one modular scale (for example a ratio of 1.2 or 1.25).
- Font loading: `font-display: swap`, preload only the one most used
  face, subset to the needed characters, total font weight under 200 KB.

Decision points:

- Whether the typeface pair stays or changes.
- The font weight budget, which stage 6 verifies.

## Stage 5: Message

Effort: medium. Owns: POSITIONING `Story Frame`, `One-Sentence Pitch`.

Method: build a seven-part customer story. The customer is the main
character. The brand plays the helper, not the hero.

1. Want: the one thing the customer is after.
2. Problem, at three levels: the outer obstacle, how it makes the
   customer feel, and why it is wrong that they must face it.
3. Helper: the brand shows that it understands the pain (empathy) and that
   it can solve it (authority: numbers, logos, credentials).
4. Plan: 3 or 4 simple steps that make the path feel safe.
5. Calls to action: one direct (buy, book, start) and one transitional
   (a free guide, a sample, a demo video).
6. Failure: what the customer loses if nothing changes.
7. Success: what their life looks like after.

Then draft three to five one-sentence pitches. Each names who is helped,
what they struggle with, and the outcome they get.

Decision points:

- Which pitch someone could say back after hearing it a single time.
- Which inner (feeling-level) problem the copy must name.

## Stage 6: Speed

Effort: medium to large. Owns: METRICS `Speed Baselines`, WEBSITE
`Audit Issues` (speed rows).

Method: count network round trips as the biggest cost. Use field data at
the 75th percentile of page loads, separately for mobile and desktop.
Targets are the "good" thresholds of Google's Web Vitals, limits included:

- INP, the delay from an input to the next frame: at or under 200 ms.
- CLS, how far the layout jumps: at or under 0.1.
- LCP, the time to draw the biggest visible element: at or under 2.5 s.

TTFB, the wait from the start of navigation to the first server byte, is
a diagnostic, not a target: a slow TTFB explains a slow LCP.

Record a baseline and a target for each, per device type. Then look for:

- The largest above-the-fold element, to preload or give high fetch
  priority.
- Images, embeds and ads with no reserved space (set width and height or
  an aspect ratio).
- Scripts that can be deferred or loaded later.
- Critical styles that can be inlined.
- Fixed assets without long cache lifetimes (hashed file names plus a
  long cache lifetime).
- Old HTTP/1.1 habits that hurt on HTTP/2: domain sharding, heavy
  concatenation, image sprites.

Decision points:

- When the page barely renders, fix the Largest Contentful Paint issue
  first or not.
- Which fixes ship directly and which need a split test.

## Stage 7: Memorability

Effort: small to medium. Owns: POSITIONING `Key Messages`.

Method: score each key message 0 to 2 on six qualities (from the Heath
brothers' "Made to Stick" model):

1. Simple: one core idea.
2. Unexpected: it breaks a guess the reader had.
3. Concrete: the reader can picture it.
4. Credible: it carries its own proof.
5. Emotional: the reader feels something.
6. Story: a short narrative carries it.

Then:

- Swap abstract claims for concrete details only where a source proves
  the detail ("saves time" becomes "your invoice is out in 4 minutes" only
  when real invoices were timed). Without proof, keep the claim
  qualitative or cut it. Never write a figure that has no source.
- Name the single idea that a visitor should keep.
- Turn sourced statistics into human-scale comparisons, and keep their
  exact numbers (37%, not "about a third").

Record each message per page area with its score and the source and
context of each figure in it.

Decision points:

- The single core message.
- Which abstract claims turn into which concrete details.

## Stage 8: Error prevention

Effort: medium. Owns: WEBSITE `Audit Issues` (flow rows), DESIGN
`Usability Issues` (flow rows).

Scope: the flows that lead to the target action, for example account
creation, the checkout and first-time setup.

Check:

- Each control makes clear what it does before it is used.
- Constraints stop a bad entry before it happens (for example a calendar
  control instead of typed dates, a send button that stays off until all fields pass, or input
  masks).
- Feedback after each action arrives within about 0.1 s (Jakob Nielsen's
  response-time limits).
- Risky actions are set apart from common ones and can be undone.
- Every error text explains the failure and the way to recover. It never
  blames the visitor.

Decision points:

- Which error messages give way to a constraint that blocks the bad
  input.
- Which confirmation dialogs give way to undo.
