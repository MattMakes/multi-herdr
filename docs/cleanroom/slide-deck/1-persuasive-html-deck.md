# Persuasive single-file HTML slide deck builder

Spec `spec-persuasive-html-deck` for the skill `slides`.

The skill turns a topic and an optional slide count into one self-contained HTML presentation. It picks a deck structure that fits the audience and goal, writes each slide's copy with a named persuasion formula, chooses a layout per slide, and outputs a keyboard and click navigable deck that works offline with no remote resources. All of its planning knowledge (15 deck structures, 5 core copy formulas, 14 layouts) ships inside the skill text.

## Purpose

Help the agent plan and produce a persuasive, data-aware presentation as a single HTML file, guided by built-in knowledge of deck structures, copy formulas and slide layouts.

## Triggers

- The user asks for a pitch deck, sales deck, product demo deck or marketing presentation.
- The user asks for slides that show business numbers as charts.
- The user asks for help choosing a slide structure or slide layouts for a talk.
- The user asks for punchier or more persuasive wording on presentation slides.
- The user invokes the skill with the create subcommand, or with only a topic and a slide count.

## Outputs

- One HTML file that holds the whole deck: markup, styles and navigation script inline.
- A short note to the user that names the chosen deck structure and the number of slides.

## Capabilities

- writes: The one HTML deck file at the location the user chooses, or a default file name in the current project.

## Public contract

- cli-flag `create`: The one subcommand. It builds a new deck from the remaining text: a topic, then an optional slide count.
- file-format `single-file HTML deck`: One standalone HTML5 document with inline CSS and inline script. Slides are sibling blocks inside one deck container, and exactly one carries the visible state at a time.
- config-key `--color-primary`: CSS custom property for the brand primary color, used for highlights, calls to action, the progress bar and chart lines.
- config-key `--color-secondary`: CSS custom property for secondary accents.
- config-key `--color-background`: CSS custom property for the page and slide background.
- config-key `--primitive-gradient-primary`: CSS custom property for the gradient painted into title text.
- config-key `--typography-font-heading`: CSS custom property for the headline font family.
- config-key `--typography-font-body`: CSS custom property for the body text font family.

## Behaviors

- b1. Given The argument text starts with the word create., when The skill reads its arguments., then It runs the deck creation flow and treats the rest of the text as the topic, followed by an optional slide count.
- b2. Given The first argument word is not a known subcommand, or there are no arguments., when The skill reads its arguments., then It runs the deck creation flow with the whole argument text as the topic. It never turns an argument word into a file location, and it loads no file outside its own bundled guidance. With no topic at all, it asks the user for one.
- b3. Given A topic, an audience and a goal are known or inferred., when The skill plans the deck., then It selects a deck structure from its catalogue by matching the goal: fundraising maps to the seed pitch, Series A or short investor pitch structures; selling maps to sales pitch or product demo; internal updates map to quarterly business review, all-hands or board meeting; public speaking maps to conference talk or workshop; proving value maps to case study or competitive analysis; lead generation maps to webinar.
- b4. Given The skill needs the catalogue of deck structures., when It looks up a structure's typical size, goal and audience., then It uses these 15 entries. Seed pitch: 10 to 12 slides, win early-stage money from venture investors. Short investor pitch: 10 slides, pitch investors inside a 20 minute slot with large type. Series A: 12 to 15 slides, win growth-stage money from growth funds. Product demo: 5 to 8 slides, show prospective customers the product working. Sales pitch: 7 to 10 slides, win a deal with qualified buyers. Contrast story arc: any length, shift how any audience sees a situation. Problem, solution, benefit: 3 to 5 slides, persuade people who are short on time. Quarterly business review: 10 to 15 slides, report progress to leadership. All-hands: 8 to 12 slides, align staff. Conference talk: 15 to 25 slides, build thought leadership with event attendees. Workshop: 20 to 40 slides, teach learners a skill. Case study: 8 to 12 slides, prove results to prospective customers. Competitive analysis: 6 to 10 slides, support an internal strategy decision. Board meeting: 15 to 20 slides, brief directors. Webinar: 20 to 30 slides, capture leads from sign-ups.
- b5. Given The chosen structure is seed pitch, sales pitch or product demo., when The skill orders the slides., then It uses the expanded sequence. Seed pitch, 10 slides: opening hook; the problem; the solution; traction so far; market size; the product; how the business earns money; the team; financial outlook; the funding ask. Its mood opens on curiosity, passes through frustration and then hope, builds confidence and trust, and closes on urgency. Sales pitch, 9 slides: a hook tailored to the buyer; the buyer's problem; what doing nothing costs; the offered solution; evidence and customer stories; what sets the offer apart; price and return on investment; answers to likely objections; a call to action with next steps. Its mood opens on connection, moves to frustration then fear, turns to hope, builds trust and confidence, and closes on urgency. Product demo, 6 slides: a hook that states the problem; an overview of the solution; a live walkthrough or screen captures; main features; benefits and pricing; a call to action. Its mood opens on curiosity, moves to frustration, turns to hope, builds confidence, and closes on urgency.
- b6. Given The chosen structure is the contrast story arc., when The skill orders the slides., then It alternates slides between the painful present and a better possible future, twice, then ends on a resolved new state.
- b7. Given The chosen structure has no expanded sequence in the catalogue., when The skill orders the slides., then It builds a sensible sequence for that structure's goal and audience, and it still plans a mood progression that ends on a clear next step.
- b8. Given The user gives a slide count., when The skill plans the deck., then The deck has exactly that many slides. Without a count, the skill uses a count inside the typical range of the chosen structure. It tells the user which structure it used.
- b9. Given The skill writes copy for a slide., when It chooses a core copy formula., then It uses 1 of these 5. Problem-Agitate-Solution suits pain-point slides: ask about the pain, show how often it hurts and what it costs, then present the fix. Attention-Interest-Desire-Action suits closing and call-to-action slides: a bold claim, a benefit detail, proof from others, an explicit request. Features-Advantages-Benefits suits feature and product slides: name the feature, say what it enables, say why that matters to the listener. Cost of Inaction suits urgency slides: state what is lost for each period the status quo continues. Before-After-Bridge suits transformation and case-study slides: the painful before, the desired after, and the product as the link.
- b10. Given A slide has a known role., when The skill aims the copy., then It maps role to formula and target emotion. Title or hook: Attention-Interest-Desire-Action or a short hook line, curiosity. Problem: Problem-Agitate-Solution, frustration. Cost or risk: Cost of Inaction, fear. Solution: Features-Advantages-Benefits or Before-After-Bridge, hope. Features: Features-Advantages-Benefits, confidence. Traction: a stack of proof points, trust. Social proof: a customer testimonial, trust. Pricing: a stack of value items, confidence. Call to action: Attention-Interest-Desire-Action with urgency, urgency.
- b11. Given The skill writes a slide headline., when It wants extra punch., then It may use 1 of these headline shapes: a command to quit a bad habit; a promise of a result within a stated time; a claim of a better way to do a task; a reason a named audience prefers the product; a numbered list of ways to reach a goal; a declaration that the old way is over, followed by the new way; a do-not instruction paired with a better alternative; a journey phrase from a pain to a benefit; a count of customers who trust the product; an invitation to join well-known named customers; a mention of press coverage.
- b12. Given A slide's purpose is known., when The skill picks a layout., then It picks 1 of these 14 and uses the listed entrance animation. Title, for a first impression, fade up. Problem statement, to set out the pain, staggered children. Solution overview, to introduce the answer, scale in. Feature grid of 3 to 6 cards, 3 columns on desktop, staggered children. Metrics dashboard of 3 or 4 key numbers, 4 columns on desktop, staggered scale in. Comparison table, to weigh options, fade up. Timeline, to show progress over time, staggered children. Team grid, to introduce people, staggered children. Testimonial quote, fade up. Two-column split, to contrast two things, fade up. Big number hero, for one striking metric, count up. Product screenshot, scale in. Pricing cards, with the popular tier about 5 percent larger, staggered children. Closing call to action, pulse.
- b13. Given The skill chooses how a slide looks., when It decides layout, color and type., then It asks 4 questions in order. What the slide must achieve decides the layout. Which emotion it must trigger decides the color emphasis. What kind of content it holds decides the type scale. Whether its position calls for a pattern break decides whether it becomes full-bleed. In decks of 6 or more slides it places a full-bleed pattern-breaking slide near the one-third and two-thirds points.
- b14. Given The skill adds visual polish., when It picks a treatment for a slide., then It may use: a soft glow gradient on title and call-to-action slides; a subtle border on problem statements; an icon above the text in feature grids; a drop shadow around product screenshots; a highlighted, slightly larger popular pricing tier; a dark overlay on background pictures; a paired contrast for before and after; grayscale client logos. Cards come in 5 styles: icon at left, accent bar, metric, avatar for people, and pricing. Metrics may use gradient text, an oversized 120 pixel or larger number, a small inline trend line, or a row of conversion-stage numbers.
- b15. Given A slide uses an entrance animation., when The slide becomes visible., then Fade up rises about 30 pixels while fading in over about 0.6 seconds. Scale in grows from 90 percent to full size while fading in over about 0.5 seconds. Staggered children fade up 1 child after another, about 0.1 seconds apart. Staggered scale in scales children in 1 after another, about 0.1 seconds apart. Count up counts a number from 0 to its value over about 1 second. Pulse repeats a gentle size pulse on the call-to-action element.
- b16. Given The generated deck is opened in a browser., when The page loads., then Only the first slide is visible, a slide counter shows 1 of the real slide total, and a thin progress bar across the top shows the fraction of slides reached.
- b17. Given A deck is open., when The viewer presses Right Arrow or Space, clicks the next button, or clicks anywhere outside the navigation controls., then The next slide fades in over about 0.4 seconds, the old slide hides, and the counter and progress bar update. On the last slide nothing advances.
- b18. Given A deck is open., when The viewer presses Left Arrow or clicks the previous button., then The previous slide shows. On the first slide nothing moves back. The arrow and space keys do not scroll the page.
- b19. Given The viewport is wider than 768 pixels., when The deck renders., then The slide area keeps a 16:9 shape, centered and letterboxed when the window ratio differs. Previous and next buttons sit as round buttons at the bottom center with the counter between them.
- b20. Given The viewport is 768 pixels wide or narrower., when The deck renders., then The slide area fills the window, padding and font sizes shrink, multi-column layouts drop to 2 columns and split layouts to 1 column. At 480 pixels or narrower every grid drops to 1 column and the navigation buttons get smaller.
- b21. Given A slide presents numeric series such as monthly revenue., when The skill builds that slide., then It draws a line, bar, doughnut or radar chart sized to stay inside the slide, with a muted grid, light axis labels, no legend for a single series, and the brand primary color for the data.
- b22. Given Brand colors or fonts are supplied by the user or are visible in the conversation., when The skill writes the deck styles., then It sets them as CSS custom properties for primary color, secondary color, background color, a primary title gradient, heading font and body font. Without them it uses a near-black background, a warm coral primary color, a coral-to-orange title gradient and clean sans-serif fonts as defaults.
- b23. Given A slide uses a background picture., when The skill builds that slide., then It uses an image the user supplied as a local file or embedded data, lays a dark semi-transparent gradient over it, and places the text above the overlay for contrast.

## Errors

- When the requested slide count is 0, negative or not a number, the skill ignores it, uses the structure's typical count, and says so.
- When the requested slide count is far outside the chosen structure's range, the skill still honours it and warns that the structure was compressed or extended.
- When chart data is requested but no numbers are available, the skill asks the user for the figures or marks the chart slide with clearly labelled placeholder values.
- When the user asks for a background image but supplies none, the skill uses a solid or gradient background instead of fetching a picture from the internet.

## Invariants

- The generated deck loads no script, stylesheet, font or image from any remote host. It works with the network off.
- Any chart drawing code in the deck is inline in the file. The skill never adds a script tag that points at a content delivery network.
- The skill never runs a program, never calls an external search tool and never reads catalogue data files. All structure, formula and layout knowledge ships inside the skill text.
- The skill writes only the deck file the user asked for. It does not create or change design token files, brand documents or source folders.
- Argument words select at most a known subcommand. They are never used to build a path to any file.
- Every count the skill states about its catalogues matches the entries it actually lists: 15 deck structures, 3 expanded structures, 5 core copy formulas and 14 layouts.
- Every animation name a slide uses is defined inside the same deck.
- Exactly one slide is visible at a time, and the counter total always equals the number of slides in the file.
- Clicks on the navigation controls never also trigger the click-anywhere advance.

## Test scenarios

- t1. Explicit subcommand with topic and count. Expected: A single HTML file with 10 slides that follows the seed pitch sequence, from opening hook to funding ask.
- t2. Topic without the subcommand word. Expected: The skill treats the whole text as the topic, picks the quarterly business review structure, and builds a deck with 10 to 15 slides.
- t3. Hostile first word. Expected: The skill loads no file named by the argument. It treats the text as a topic or asks for a clear topic.
- t4. Keyboard navigation bounds in a 4-slide deck. Expected: The counter stays at 1 of 4 after Left Arrow, then reads 2, 3, 4 and stays at 4 of 4. The progress bar ends at full width.
- t5. Click on a navigation button. Expected: The counter reads 3 of 6, not 4 of 6.
- t6. Offline check. Expected: All slides render, the chart draws, and the browser makes no network request.
- t7. Narrow viewport layout. Expected: The metrics show in 4 columns, then 2 columns, then 1 column. At 1280 pixels the slide area is 16:9.
- t8. Copy formula on a problem slide. Expected: The copy names the pain, sharpens it with a recurring consequence, then presents the product as the fix.
- t9. Invalid slide count. Expected: The skill ignores the count, uses a workshop-sized deck of 20 to 40 slides, and tells the user why.

## Open questions

- Whether the rewrite should draw charts with hand-built inline SVG, or embed a full charting library inline in each deck. Inline SVG keeps decks small. An embedded library gives richer chart types.
- The role-to-formula mapping names several devices (hook line, proof stack, value stack, testimonial, scarcity, story arc, urgency) that the source never defines. The rewrite either defines each briefly or drops them from the mapping.
- The source assigns 2 layout animations that it never defines (staggered scale in and pulse) and 1 with no motion defined (count up). This spec defines all 3. The exact timings are my choice.
- No default output file name or folder is stated in the source.
