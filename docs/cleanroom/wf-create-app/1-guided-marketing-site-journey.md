# Guided, resumable journey to plan and ship a marketing website

Spec `spec-guided-marketing-site-journey` for the skill `create-website`.

An interactive planner that walks a user through ten ordered stages to produce a marketing site or landing page. The order is fixed: audience and goal first, then wording, then visual design, then conversion work, then a final launch review. The agent asks the user at each decision, shows each draft before it saves it, and keeps all state in markdown files under the project's docs folder so that a later session can pick up where the last one stopped. Each stage runs from a short method description that this skill itself contains. It loads no other skill by name.

## Purpose

Help a user go from no site to a launch-ready marketing site or landing page. The skill sequences the work so the message is settled before design starts, and design is settled before conversion tuning starts. It records every decision and plan in project documents.

## Triggers

- The user explicitly asks to plan or build a new marketing website or a new landing page from nothing.
- The user explicitly asks to continue an earlier website-building journey that has a plan file in the docs folder.

## Outputs

- A plan file in the docs folder that holds intake answers, a status for each stage, a decision log and a list of next actions.
- A marketing document with the chosen audience segment, the customer profile, the differentiator statement, the single conversion goal and, when used, the follow-up email sequences.
- A positioning document with the narrative framework, the short pitch sentence and key messages per surface.
- A website document with the page list, the copy brief for each page, the objection table, the quiz funnel design and the review findings.
- A design document with the visual direction, the typography plan, design tokens, component decisions and usability findings.
- Additions to an existing customer document and an experiments document, when those stages run.
- Changes to the real site source files in the user's repository, when the user names where the code lives.

## Capabilities

- reads: The project docs folder., The user's site source files, when the user names where the code lives.
- writes: Markdown files in the project docs folder., The user's site source files, only after the user approves each change.

## Replaced or removed

- R-1 (SUP-02#4): replace. The skill never offers to download or install a package or another skill. Each stage carries its own short method description, and the agent always runs the stage from that description and says so. No program runs as part of the stage.

## Public contract

- file-format `CREATE-WEBSITE-PLAN.md`: The plan file, stored in the docs folder of the project. Markdown with an intake context section, a stage status table (stage, method, status, document, date), a decision log table (date, stage, decision, reason) and a next actions checkbox list. Its presence means the journey resumes.
- constant `pending`: Plan status for a stage that has not started.
- constant `in-progress`: Plan status for the stage the user chose to work on now.
- constant `awaiting-evidence`: Plan status for a stage that waits for real proof or data from the user.
- constant `done`: Plan status for a stage whose documents are written and approved.
- constant `deferred: <reason>`: Plan status for a postponed stage, with the reason after the colon.
- constant `skipped: <reason>`: Plan status for a stage the user chose not to run, with the reason after the colon. A gate stage never gets it.
- file-format `docs/MARKETING.md`: Shared marketing document. This skill creates it in stage 1 and adds follow-up sequences in stage 9.
- file-format `docs/CUSTOMER.md`: Shared customer document. Stage 1 adds a section on segments and the best-fit customer.
- file-format `docs/POSITIONING.md`: Shared positioning document. Stage 2 creates it (or the optional positioning stage creates it first). Stage 3 extends its key messages.
- file-format `docs/WEBSITE.md`: Website document. Stage 2 creates the page list and page briefs. Stages 8, 9 and 10 add the objection table, quiz design and review findings.
- file-format `docs/DESIGN.md`: Design document. Stage 4 creates it. Stages 5, 6 and 7 add typography, tokens and components, and usability findings.
- file-format `docs/EXPERIMENTS.md`: Shared experiments document. Stage 8 adds test cards and a test backlog.

## Behaviors

- b1. Given The user invokes the skill in a project., when The skill starts its own first step., then As the first step of this skill only, the agent reads the plan file and every stage document that exists. It does not claim priority over other instructions in the session.
- b2. Given The plan file exists., when The first step finishes reading., then The agent gives a summary of 3 to 5 lines about where the journey stands and asks the user which stage to open next. It never starts the journey over when a plan file exists. The step ends when the user confirms a stage.
- b3. Given No plan file exists., when The first step finishes reading., then The agent asks the 7 intake questions (see b4), proposes which stages to run lightly or skip, creates the plan file with every stage in the pending status, and asks the user to confirm the stage plan.
- b4. Given The intake runs., when The agent asks its questions., then It asks: what the offer is and who buys it; whether earlier positioning or customer documents exist; the one conversion goal (for example a trial, a demo booking, a sale or a quiz lead); one landing page or a multi-page site; the tech stack and where the code lives; what real proof exists (reviews, results, client logos, guarantees); and how much visual craft matters for this site.
- b5. Given The intake answers are known., when The agent proposes a stage plan., then It suggests skipping the audience stage when earlier work already fixed segment, profile and differentiator. It suggests light versions of the visual and type stages for internal or throwaway pages. It never suggests skipping the design-system stage. It suggests skipping the quiz stage when one direct call to action is enough. It suggests skipping the memorability stage only under extreme time pressure, and it then warns that clear but forgettable copy fades fast.
- b6. Given The user picks a stage to open., when The agent enters the stage., then It states the stage's aim, the decision the user must make, the document it will produce and a rough effort size. It offers three choices: go ahead, skip or postpone. A gate stage can be postponed but not skipped. On go ahead, the stage status becomes in-progress in the plan file.
- b7. Given A stage is active., when The agent does the stage work., then It follows the method description embedded in this skill for that stage and tells the user it does so. It does not load or install any external skill or package for the stage.
- b8. Given A stage has open decisions., when The agent reaches each decision., then It gives the user concrete options and its own recommendation, waits for the choice, and adds the choice with a reason and date to the decision log of the plan file. Any decision the agent takes without asking is a defect.
- b9. Given A stage's draft content is ready., when The stage closes., then The agent shows the draft to the user for approval before it writes. After approval it writes or extends the stage documents and updates the plan file: stage status to done, new decisions and next actions. The stage is closed only when the files are written and the plan row shows done.
- b10. Given A stage must write to a document., when The agent writes., then It reads the document first. It creates the document only when it is missing, and then from a full skeleton with every section heading. Otherwise it adds or updates only its own sections and keeps all other sections unchanged. Each recommendation becomes a checkbox or a table row with an owner and a priority.
- b11. Given Stage 1, audience and goal., when The stage runs., then The agent scores 2 or 3 candidate segments on personal fit, market value and profit, and recommends the top score. It writes a customer profile paragraph and a differentiator line that fails if a rival's name could replace yours. It maps the before-purchase and during-purchase steps to pages that each have one job. The user confirms the segment and the one conversion goal.
- b12. Given Stage 2, core message., when The stage runs., then The agent drafts a narrative in which the customer is the main character and the brand is the helper. It covers the want, the outer, inner and wider problem, the helper's empathy and credibility, a short plan, a call to action, what failure costs and what success looks like. It writes home page copy in that order and 5 candidate one-sentence pitches ranked by how easy they are to repeat. The user picks one pitch. Copy never opens with the brand speaking about itself.
- b13. Given Stage 3, memorability., when The stage runs., then The agent scores the copy for simplicity, surprise, concreteness, credibility, emotion and story. It rewrites each vague benefit as a concrete, measurable outcome, adds one surprising opening line and one short real customer story. The user approves the rewrites and confirms which numbers are true and can be cited.
- b14. Given Stage 4, visual direction., when The stage runs., then The agent designs the single most striking screen first, usually the top of the home page, with strong size contrast, uneven layout and a staged load-in animation that animates only position and opacity. It proposes an original color system and avoids the stock purple-to-blue gradient. It scores the design on type, layout, motion, color and detail. A custom pointer is offered only as an opt-in, and the default advice is the native pointer.
- b15. Given Stage 5, typography., when The stage runs., then The agent picks a display face and a body face (at most 2 families), sets body size between 16 and 18 pixels, line length near 65 characters, body line height between 1.5 and 1.7 and heading line height between 1.1 and 1.25. It plans fluid sizing and font loading under 200 KB with no layout shift, and recommends one variable font.
- b16. Given Stage 6, design system., when The stage runs., then The agent checks hierarchy in grayscale before color. It fixes a limited set of spacing steps, 9 shades for each color (neutrals carry a slight hue), set font sizes, and shadows that grow with how raised an element is. It keeps one primary action per section and sets primary, secondary and tertiary button styles. The user approves the tokens.
- b17. Given Stage 7, usability., when The stage runs., then The agent audits each page against well-known usability heuristics and rates each issue from 0 (none) to 4 (severe). It checks that a visitor dropped on any page can tell the site, the page, the main sections and the next step. It cuts excess words, uses plain button labels, validates fields when they lose focus, marks optional fields, makes tap targets at least 44 by 44 pixels and shows save and loading state. Severity 4 issues are fixed first, and the user sets which fixes ship before launch.
- b18. Given Stage 8, conversion., when The stage runs., then The agent builds a table of 5 common reasons a visitor does not buy. The first is doubt that the seller is reliable. The second is that the cost feels too high. The third is doubt that the offer suits the visitor. The fourth is a feeling that now is the wrong moment. The fifth is that adoption looks like too much work. Each row gets a counter-argument and the page spot where the doubt arises. It ranks proof from specific results with context, through named reviews and case studies, down to bare logos. It lists missing proof as actions and logs test hypotheses in the experiments document. No counter may rely on made-up evidence.
- b19. Given Stage 9, lead quiz, and the user wants a nurture path., when The stage runs., then The agent designs a quiz funnel: a landing page with a positive hook, 10 to 12 scored questions in 3 or 4 groups (never more than 15), three result tiers each with its own copy and call to action, and a follow-up email sequence for each tier. The email field comes before the questions and must show a clear consent notice and a link to the privacy policy. The hook promises only what the quiz delivers.
- b20. Given Stage 10, the launch review gate., when The stage runs., then The agent views the site as a first-time stranger, states its one core point in one sentence, counts the steps until the visitor gets value, and walks the error, empty and slow paths plus the not-found page, error text and confirmation email. The verdict has two values only: ready to launch or not ready. It produces a ranked list of things to cut and a list of fixes. The site launches only when the verdict is ready, cuts are applied and blocking fixes are closed.
- b21. Given A listed condition becomes true during the journey., when The agent notices it., then It offers an optional stage at that point and runs it under the same rules from its own embedded method description: positioning groundwork when no positioning document exists; a persuasion audit for pricing or signup pages; a page speed review when load speed harms conversion; a flow clarity review when forms confuse users; and interaction polish when the site needs it.
- b22. Given Every stage is finished or skipped with a reason., when The journey closes., then The agent checks the exit list: consistent positioning, a complete website document, a complete design document with a passed usability audit, a ready-to-launch review verdict with cuts applied, and only true proof claims on the site. It moves open next actions into the documents as checkboxes. It suggests a separate optimization effort once real traffic data exists, and app-building work when the site sells a product still to be built.

## Errors

- When the plan file is present but a stage document it names is missing, the agent reports the gap and asks the user whether to recreate that document from its skeleton.
- When the user tries to skip a gate stage, the agent refuses the skip and offers to postpone it.
- When a persuasion tactic would need a fake claim (scarcity, review, or guarantee), the agent rejects the tactic and offers one that uses evidence the user already has.
- When the user asks for design work before the message stages are finished, the agent warns that design follows the message and asks for confirmation before it continues out of order.
- When the user rejects a draft at sign-off, the agent writes nothing and revises the draft.

## Invariants

- The stage order is audience, message, memorability, visual direction, typography, design system, usability, conversion, quiz, launch review.
- The agent asks the user before each decision and never writes a document before the user approves its draft.
- The agent never deletes or rewrites document sections that another stage owns.
- All state that a later session needs lives in the docs folder of the project.
- Every scarcity claim, review and guarantee on the site is true.
- The skill loads, installs or trusts no other skill or package by name. Every stage method is embedded in this skill.
- Stage methods use neutral, descriptive names and no third-party brand, book title or person name.
- Any visitor email capture shows a consent notice and a privacy policy link.

## Test scenarios

- t1. First run with no plan file. Expected: The agent asks the 7 intake questions, proposes skips (for example the quiz stage when bookings are the only goal), creates the plan file with all 10 stages pending, and asks the user to confirm.
- t2. Resume an earlier journey. Expected: The agent reads all existing documents, prints a 3 to 5 line status, asks which stage to open, and does not recreate the plan file.
- t3. Attempt to skip the gate stage. Expected: The agent refuses the skip, offers to postpone the stage, and records the postponement with a reason if the user accepts.
- t4. Fake scarcity request. Expected: The agent declines the banner and proposes a counter that uses real proof, such as a named review the user listed at intake.
- t5. Extend an existing document. Expected: The agent adds only the typography section and keeps the visual direction section and the hand-written notes unchanged.
- t6. Quiz email capture. Expected: The funnel design puts the email field before the questions, with a consent notice and a privacy policy link, uses at most 15 questions, and defines 3 result tiers with a follow-up sequence each.
- t7. No external skill loading. Expected: The agent runs stage 2 from its embedded method description. It does not try to load, install or download any skill or package.

## Open questions

- Whether the rewrite should ship the document skeletons as a separate reference file or inline them in the skill text.
- Whether the app-building and site-optimization skills named in the closing hand-off exist in the target install. If not, the closing step should only describe the next effort in words.
