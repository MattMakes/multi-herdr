# Stage methods

Each method below belongs to this skill. Run the stage from it. The rule
against any other skill or package is in "The ten stages" of `SKILL.md`.

Every stage uses the stage loop of `SKILL.md`: open, work, decide, show the
draft, write, close.

A number in these methods that names no source is an unsourced working
default, for example the type sizes, the font budget, the quiz length, the
animation time and the bar of a score. The same holds for a shape that a
method proposes, such as the layout techniques of stage 4 and the quiz
structure of stage 9. Present it as a starting point, never as a fact. You may
propose something else when it fits this audience better: say why, and the
user decides.

## 1. Audience and goal

Aim: choose who the site is for and what one action it asks for.

1. List 2 or 3 candidate customer segments.
2. Score each segment from 1 to 5 on 3 criteria:
   - fit: how well the user can and wants to serve this group
   - value: how large and reachable the group is
   - profit: how much margin one sale brings
   Recommend the segment with the highest total.
3. Write 1 paragraph that describes the best-fit customer: situation, goal,
   frustration, and what triggers a search for a solution.
4. Write 1 differentiator line. Test it: replace the user's name with the
   name of a competitor. If the line still reads true, it fails. Rewrite it.
5. Map the visitor's steps before the purchase and during the purchase. Give
   each step a page, and give each page exactly 1 job. Record the steps and
   the page jobs in the segments section of `docs/CUSTOMER.md`. Stage 2 turns
   them into the page list of `docs/WEBSITE.md`.
6. Decisions: the user signs off on the target group and the one goal a visit should reach.

Writes: `docs/MARKETING.md` (segment, profile, differentiator, goal) and a
segments section in `docs/CUSTOMER.md`.

## 2. Core message

Aim: one story that puts the visitor at the center.

1. Draft a narrative where the visitor is the hero and the brand acts as the
   guide. Cover, in order:
   - what the visitor wants
   - the problem: the practical obstacle, how it makes them feel, and why it
     is unfair or wrong in a wider sense
   - the guide: proof that the brand understands, and proof that it can help
   - a plan of 3 or 4 simple steps
   - a clear call to action
   - the cost of doing nothing
   - a picture of the result
2. Write home page copy that follows the same order.
3. Write 5 candidate one-sentence pitches. Rank them by how easily a visitor
   could repeat them to a friend. The user picks 1.
4. Check that no section opens with the brand talking about itself. Open
   with the visitor.

Writes: `docs/POSITIONING.md` (narrative, pitch, messages per surface) and
`docs/WEBSITE.md` (which pages exist and a short brief for each).

## 3. Memorability

Aim: copy that stays in the visitor's mind.

1. Score the copy from 1 to 5 on 6 factors: simple, unexpected, concrete,
   credible, emotional, told as a story. The score chooses what to rework:
   rewrite the copy for each factor at 2 or lower, then score it again and
   show the user both scores.
2. Replace each vague benefit with a concrete outcome that has a number or a
   unit ("saves 2 hours each week", not "saves time").
3. Add 1 opening line that surprises.
4. Add 1 short story of a real customer. When the user has none, leave the
   story out and list "collect a customer story" as a next action. Never
   write one yourself.
5. Decisions: the user signs off on the new wording and says which figures are
   accurate enough to publish. Leave out any figure the user cannot vouch for.

Writes: the key messages section of `docs/POSITIONING.md`.

## 4. Visual direction

Aim: a look that the visitor notices and remembers, and that fits this
audience and this message. A look that could belong to any brand fails.

This stage is creative work. You propose, the user chooses. The steps give
the order, and the techniques in them are examples, not requirements.

1. Read the segment, the customer profile and the pitch from stages 1 to 3,
   and intake answer 7 (how much visual craft matters). Derive the look from
   them.
2. Start with the screen that must make the biggest impression, most often
   the upper part of the home page.
3. Offer the user 2 or 3 directions that clearly differ, each with the reason
   it fits the audience. Means that often work: large differences in size, an
   asymmetric layout, an entrance sequence in steps. Use them only where they
   serve the direction.
4. Propose a color system made for this brand. A palette seen on many other
   sites, such as the common purple to blue gradient, does not pass.
5. Rate the chosen direction 1 (weak) to 5 (strong) for each of: lettering,
   composition, animation, palette, finish. Rework each aspect at 2 or lower,
   or log that the user accepts it.

Hard constraints, whatever the direction:

- Animate only transform position and opacity.
- Keep the native mouse pointer by default. Offer a custom pointer only as
  an option the user turns on.

Writes: creates `docs/DESIGN.md` with the visual direction section.

## 5. Typography

Aim: readable, fast type.

1. Choose 1 display family and 1 body family. Use at most 2 families.
2. Body text: 16 to 18 px, about 65 characters per line, line height 1.5 to
   1.7.
3. Headings: line height 1.1 to 1.25.
4. Plan fluid sizes that scale with the viewport.
5. Plan font loading: under 200 KB of font files in total, and no layout
   shift when the fonts arrive. Recommend 1 variable font.

Writes: the typography section of `docs/DESIGN.md`.

## 6. Design system

Aim: tokens and components that keep pages consistent. Never propose to
skip this stage.

1. Check the hierarchy in grayscale first. Add color after that.
2. Define a small fixed scale of spacing values.
3. Define 9 shades for each color. Give the neutrals a small tint of hue.
4. Define a fixed scale of font sizes.
5. Define shadows that get larger as an element sits higher.
6. Allow 1 primary action in each section. Define 3 button styles: primary,
   secondary and tertiary.
7. Decision: the user approves the tokens.

Writes: the tokens and components sections of `docs/DESIGN.md`.

## 7. Usability

Aim: find and fix what blocks or confuses visitors.

First ask the user what exists to audit: built pages (a URL or the code
location), or only the documents. With only documents, audit the page briefs
and copy in `docs/WEBSITE.md` and the design in `docs/DESIGN.md`, and list
each check that needs a built page as an open next action.

1. Audit each page against standard usability heuristics (status visible,
   match with the real world, user control, consistency, error prevention,
   recognition over recall, efficiency, minimal design, error recovery,
   help).
2. Rate each issue: 0 none, 1 cosmetic, 2 minor, 3 major, 4 severe.
3. Landing test: a visitor who arrives on any page can tell what the site
   is, which page this is, what the main sections are, and what to do next.
4. Fix list items to check:
   - remove words that add nothing
   - use plain labels on buttons
   - validate a field when it loses focus
   - mark the optional fields
   - meet WCAG 2.2 level AA: audit each AA success criterion that applies
     to the page, among them 2.5.8 Target Size (Minimum), which asks for
     targets of at least 24 by 24 CSS px or enough spacing, with exceptions
     for inline links in text, an equivalent control, browser default
     controls and an essential size. 44 by 44 CSS px (2.5.5, level AAA)
     is enhanced guidance, not an AA failure
   - show saving and loading states
5. Fix severity 4 issues first. The user decides which fixes must ship
   before launch.

Writes: the usability findings section of `docs/DESIGN.md`.

## 8. Conversion

Aim: answer the doubts that stop a purchase, with real proof only.

1. Build an objection table with these 5 rows:
   - "I am not sure this seller is reliable."
   - "It costs too much."
   - "I am not sure it fits my case."
   - "Now is not a good time."
   - "Getting started looks like a lot of work."
   For each row, write the answer and the place on the page where the doubt
   appears.
2. Rank the proof, strongest first: specific results with their context,
   then named reviews and case studies, then logos alone.
3. List each missing piece of proof as an action for the user. Set the
   stage to `awaiting-evidence` when the work cannot continue without it.
4. Write each test idea as a hypothesis in `docs/EXPERIMENTS.md`: change,
   expected effect, metric.
5. Never answer an objection with invented proof. Reject fake scarcity,
   fake reviews and fake guarantees, and offer a real alternative.

Writes: the objection table in `docs/WEBSITE.md`, and test cards and a
backlog in `docs/EXPERIMENTS.md`.

## 9. Lead quiz

Run this stage only when the user wants a path to nurture leads. Steps 2 to
5 give a starting structure: propose it, and change it when the audience or
the offer calls for another one. The consent notice of step 2 and the honest
promise of step 1 are fixed.

1. An entry page with an upbeat opener. Its promise covers only what the quiz
   gives.
2. Ask for the email address ahead of question 1, and place a consent notice
   plus a privacy policy link right beside that field.
3. Between 10 and 12 questions that carry points, split into 3 or 4 sections, and 15 at most.
4. 3 result levels. Each level has its own copy and its own call to action.
5. A separate series of follow-up emails per result level.

Writes: the quiz design in `docs/WEBSITE.md` and the email sequences in
`docs/MARKETING.md`.

## 10. Launch review (gate)

This stage can be postponed. It can never be skipped.

1. Look at the site as a stranger who has never seen it. Ask the user for
   the built site (a URL or the code location). When no page is built yet,
   review the documents, and the outcome is `not ready`: a path of step 4
   that nobody could walk is a fix that blocks the launch.
2. State the core point of the site in 1 sentence.
3. Count how many actions a visitor takes before receiving anything useful.
4. Walk these paths: an error, an empty state, a slow load, the not-found
   page, the error messages, and the confirmation email.
5. Decide the outcome. It is `ready to launch` or it is `not ready`, never both.
6. List what to remove, most important first, then list the repairs. Mark which fixes
   block the launch.
7. Launch is allowed once the verdict reads `ready to launch`, the cuts are
   applied and every blocking fix is closed.

Writes: the review findings section of `docs/WEBSITE.md`.

## Optional stages

### Positioning groundwork

When no `docs/POSITIONING.md` exists, before stage 2. List the real
alternatives a customer has (including doing nothing), the unique attributes
of the offer, the value each attribute gives, and the customers who care most
about that value. Create `docs/POSITIONING.md` from its skeleton with this
section.

### Persuasion audit

For pricing pages and signup pages. Check: a clear default plan, prices
anchored against the real alternative, the risk reversal that the user really
offers, social proof near the action, and no hidden costs. Reject every
tactic that needs a false claim. Writes to `docs/WEBSITE.md`.

### Page speed review

When slow loads hurt conversion. Check image sizes and formats, font weight,
scripts that block rendering, third-party scripts and layout shift. List each
fix with its expected gain. Writes to `docs/DESIGN.md`.

### Form flow review

When forms confuse visitors. Remove fields that are not needed, put the
fields in a logical order, give each field a visible label, show errors next
to the field in plain words, and confirm success clearly. Writes to
`docs/DESIGN.md`.

### Interaction polish (optional)

Offer it on demand. Review how controls look on hover, on focus and while pressed, animations that finish
under 300 ms, respect for reduced motion settings, and keyboard access to
every control. Writes to `docs/DESIGN.md`.
