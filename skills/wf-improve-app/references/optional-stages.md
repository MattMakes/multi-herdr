# Optional stages

Offer an optional stage at the first point where its condition becomes true. A core stage's rules apply to it in full: announce it, offer proceed, skip or defer, ask at each decision point, show a draft, write only after approval. It runs from the method summary below. Add it to the plan's stage table as `O1`, `O2`, ... once the owner accepts it. Optional stages need stage 1 `done`, like every other stage after the gate.

## iOS interface fit

Condition: the app ships on iOS.

Method: check each key screen against Apple's platform conventions. Navigation uses a tab bar for top-level sections and a navigation stack for depth. Touch targets are at least 44 by 44 pt (Apple Human Interface Guidelines). Text supports Dynamic Type. Safe areas, dark mode and system gestures (swipe back, pull to refresh) work as users expect. Use system controls before custom ones.

Decision point: which custom patterns to replace with system ones.

Writes: rows tagged with source `platform` under the audit findings heading of `docs/DESIGN.md`, plus backlog rows.

## Cheap test before a costly build

Condition: a fix or idea needs a large build.

Method: state the riskiest assumption behind it. Design the smallest test that could prove it wrong: a fake door button, a manual concierge version, a clickable prototype, or a few user interviews. Set the pass threshold before the test.

Decision point: which assumption to test, and the pass threshold.

Writes: the backlog row, with the test as its success metric.

## Weekly user contact

Condition: ideas come from opinion, not from users.

Method: set up a standing weekly touchpoint with at least 1 real user (interview, call or session recording review). Keep a short log: date, who, what we learned, which backlog row it changes.

Decision point: who owns the weekly slot, and which channel.

Writes: a checkbox in the plan's next steps with an owner, and `docs/PRODUCT.md` `## Outcome Roadmap` when a learning changes priorities.

## First-run activation

Condition: the audits show users drop off during onboarding.

Method: define the activation moment (the first time the user gets real value). Count the steps to reach it and remove every step that is not needed for it. Defer account setup and settings until after value. Replace empty first screens with sample data or a single guided action.

Decision point: the activation moment, and which steps to remove.

Writes: `## UX Audit Findings`, the backlog with activation rate as the metric.

## Reading comfort

Condition: the app is text-heavy (articles, documents, long messages).

Method: choose readable defaults: body text at least 16 px (unsourced rule of thumb), line length 45 to 75 characters (Bringhurst), and contrast of 4.5:1 or more (WCAG 2.1 success criterion 1.4.3). Give users control over text size. Then test WCAG 2.1 success criterion 1.4.12 apart from the defaults: apply all of its text-spacing overrides together (line height 1.5, paragraph spacing 2, letter spacing 0.12 and word spacing 0.16 times the font size), and confirm that no text is clipped and no control is hidden or lost.

Decision point: which reading screens to change first.

Writes: `docs/DESIGN.md` `## Tokens`, the backlog.

## Outcome-based backlog

Condition: the backlog is only a list of features.

Method: rewrite each feature as the user outcome or problem it serves, and link it to the goal from stage 1. Drop or park items that serve no outcome.

Decision point: which items to drop or park.

Writes: `docs/PRODUCT.md` `## Outcome Roadmap`.
