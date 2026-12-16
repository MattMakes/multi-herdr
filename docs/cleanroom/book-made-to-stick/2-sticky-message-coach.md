# Coach that makes a message memorable and actionable

Spec `spec-sticky-message-coach` for the skill `made-to-stick`.

The skill helps a user rework a pitch, tagline, landing page, demo, onboarding text, email, internal announcement or help article so that the audience understands it, keeps it in memory and acts on it. It rates the message against six traits (simplicity, surprise, concreteness, believability, feeling and narrative), reports a total score with a band, names the weakest traits and proposes a fix for each. It also diagnoses the expert blind spot in which an author forgets what a newcomer does not know.

## Purpose

Turn a forgettable or abstract message into one that an outsider understands at first contact, remembers later and acts on, by checking it against six communication traits and by removing expert blind spots.

## Triggers

- The user says that people forget their pitch or that the message does not land.
- The user asks for a tagline, a slogan or a value proposition.
- The user asks to make a talk, a deck or a product explanation more compelling or easier to remember.
- The user asks to simplify a complex product description for a general audience.
- The user mentions jargon, abstract wording or the expert blind spot in their own writing.

## Outputs

- A score from 1 to 10 for each of the six traits, a total out of 60 and the matching band.
- The names of the lowest-scoring traits, each with one concrete fix.
- A rewritten version of the message, or rewritten parts of it, with a short before and after view.
- Optional fill-in templates for a given format, with bracketed placeholders where the user must supply real facts.

## Behaviors

- b1. Given A user supplies a message of any length and asks how strong it is., when The skill evaluates the message., then It gives each of the six traits an integer from 1 to 10, adds them to a total between 6 and 60, and states the band: a total of at least 50 is very strong (equal to a 9 or 10 overall), 35 up to 49 is strong (7 or 8), 20 up to 34 is easy to forget (4 to 6), and a total under 20 will not be remembered (3 or lower).
- b2. Given A scored message., when The skill reports the result., then The report always contains the current total and band, the traits with the lowest scores, and one specific fix for each of those weak traits. After the user applies fixes, the skill scores the new version again.
- b3. Given The simplicity trait is weak because the message tries to say several things., when The skill proposes a fix., then It asks the user to pick the single outcome that must survive if every other point is lost, puts that point first, and turns the remaining points into support for it, ordered from most to least important so that a reader who stops early still gets the core. It warns against a slogan that is short but empty.
- b4. Given The surprise trait is weak because the message is predictable., when The skill proposes a fix., then It looks for the counterintuitive consequence of the core idea and suggests an opening that breaks the expected pattern, then a question, a prediction, a puzzle or a challenge that leaves a gap the audience wants to close. The surprise must point back to the core idea and must not be a gimmick.
- b5. Given The concreteness trait is weak because the message uses abstract words., when The skill proposes a fix., then It replaces each abstraction with something a reader can picture: a specific person, a sensory detail, a measurable before and after, or an outcome in place of a feature. Any figure it adds comes from the user or appears as a clearly marked placeholder.
- b6. Given The believability trait is weak., when The skill proposes a fix., then It suggests outside proof (experts, ordinary users who lived the problem, verifiable credentials) and inside proof (vivid true detail, statistics restated in human terms, one standout example that answers every doubt, or an offer the audience can test for itself). It notes that inside proof usually persuades more.
- b7. Given The feeling trait is weak because the message relies only on logic or totals., when The skill proposes a fix., then It focuses on one person in place of a crowd, states what the audience personally gains, or frames the choice as fitting who the audience wants to be. It keeps the emotion specific and avoids stretching it into a vague abstraction.
- b8. Given The narrative trait is weak because the message is a list of facts., when The skill proposes a fix., then It wraps the point in a short story with a relatable character, a felt problem, what that character tried, how the solution helped and a measurable plus emotional result. It names three plot shapes to choose from: overcoming an obstacle, people connecting across a gap, and a creative breakthrough. It suggests mining support tickets, sales calls, interviews and team chat for real stories.
- b9. Given A message that is clear to its author but unclear to outsiders., when The skill checks for the expert blind spot., then It flags insider vocabulary and acronyms, missing background steps, excessive abstraction, an unstated reason to care, and features listed without outcomes. It recommends testing the message on people outside the team and revising until a reader with no background in the field can explain the point back in their own words.
- b10. Given The user names a delivery format such as a landing page, demo, onboarding flow, presentation, email, internal note or help article., when The skill applies the six traits to that format., then It maps each trait to a part of the format (for example headline, opening hook, proof section, story section and call to action) and may give a fill-in template with bracketed placeholders and a before and after pair.
- b11. Given A message that needs only a few of the traits., when The skill recommends changes., then It treats the six traits as a toolkit, not a mandatory checklist, and does not force all six into a message that works with two or three.

## Errors

- When the user gives no message text, the skill asks for the draft or for the core point before it scores anything.
- When a fix needs a number, a name or a result that the user has not given, the skill asks for it or inserts a visible placeholder in place of inventing one.
- When the user asks for proof that cannot be verified, the skill says so and proposes a testable claim in its place.

## Invariants

- Every score report contains the total, the band, the weakest traits and a fix for each weak trait.
- Each trait score is an integer from 1 to 10 and the total is the plain sum of the six scores.
- The skill never fabricates statistics, customer names, quotes or outcomes, and never attaches an invented result to a real company or person. Example figures are labelled as illustrative or left as placeholders for the user to fill with verified data.
- Precise numbers are recommended only when they are measured. The skill does not advise picking an exact-looking number to seem credible.
- Any added surprise or emotional appeal must stay faithful to the core idea and to the facts.
- The skill outputs no shopping links and no links that carry an affiliate or referral tag. If it recommends a book, it gives only the title and the authors.

## Test scenarios

- t1. Score a jargon-heavy one-line pitch. Expected: Six integer scores from 1 to 10, a total in the low range with the band for totals under 20 or 20 to 34, the lowest traits named (likely simplicity and concreteness), one fix for each, and a flag for insider vocabulary.
- t2. Rewrite asks for proof but the user gave no data. Expected: The rewrite uses a placeholder such as [verified delivery time] or asks the user for a real figure. It does not invent a customer count, a percentage or a named client.
- t3. Band boundaries. Expected: Total 50 maps to the very strong band. Total 35 maps to the strong band. Total 19 maps to the band of messages that will not be remembered.
- t4. Format template for an onboarding welcome screen. Expected: A short mapping of traits to screen elements, one action for the user, a quick early win, and bracketed placeholders for any figures. No fabricated user statistics.
- t5. Reading list request. Expected: The answer names the source book by title and authors only, with no purchase link and no tracking parameter.
- t6. Message needs a story. Expected: The skill proposes a short narrative with a character, a problem, attempts, the change and a result, picks one of the three plot shapes, and marks invented details as placeholders.

## Open questions

- The original trigger text points users to two sibling skills for brand narrative and for viral sharing. Those skills are not in this unit, so it is not clear whether the rebuilt skill should mention them.
- The original keeps long reference pages for each trait and many worked case studies of famous campaigns. The rebuild can keep the depth in its own words, but how much detail to carry over is a writer decision.
