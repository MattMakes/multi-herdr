# Advisor for lean, fixed-cycle product development

Spec `spec-lean-fixed-cycle-product-method` for the skill `37signals-way`.

A knowledge skill that coaches a user through a product method built on doing less. Work gets a time budget before anyone designs it, a senior person prepares it into a short written proposal, a small group picks a few proposals per cycle, and a team of at most 3 people builds one proposal inside a fixed cycle while cutting scope to fit. The skill also advises on cutting features, replacing settings with good defaults, and writing plain interface text. It grades plans on a 0 to 10 scale and names the changes needed to reach 10. It has no scripts and needs no tool access.

## Purpose

Help a person plan, scope, schedule and run product work with fewer features, smaller teams, fixed time boxes and fewer meetings, and give a numeric grade with concrete fixes.

## Triggers

- The user names the fixed-time, flexible-scope product method, or one of the books by its originating company.
- The user asks how to set a time budget for a feature instead of estimating it.
- The user asks how a small leadership group should choose which proposals get built in the next cycle.
- The user asks how to write a proposal that frames a problem, its time budget, a rough solution, known risks and explicit exclusions.
- The user asks how to sketch a user flow as screens, controls and arrows before any visual design.
- The user wants to replace a large shared backlog or a long multi-quarter roadmap.
- The user asks how to track progress by separating unknown work from known work instead of using percent complete.
- The user asks whether to cut a feature, retire a little-used feature, or turn a setting into a fixed default.
- The user asks for plain wording for buttons, labels, empty screens or error text in a product.

## Outputs

- A grade from 0 to 10 for a plan, a scope or a team process, with the specific changes that would raise it to 10.
- A drafted or reviewed written proposal with 5 parts: the problem as a user story, the time budget, a rough solution, the risks that could blow up scope with how each is handled, and the explicit exclusions.
- A text-only flow sketch that lists screens, what the user can act on in each screen, and arrows to the next screen.
- A cycle plan that names which proposals get a team, which get declined, and what the 2-week gap between cycles is for.
- A feature or settings audit table with a keep, simplify or remove decision for each row.
- Rewritten interface text that is shorter, concrete and honest, including error text that says what failed and what to do next.
- A short diagnostic: a set of yes-or-no checks about the work, each with the action to take when the answer is no.

## Behaviors

- b1. Given The user shares a product plan, a feature scope or a description of how their team works., when The user asks for an assessment., then The skill gives a whole-number grade from 0 to 10 and lists the concrete changes that would move it to 10. A 9 or 10 means fixed cycles, prepared proposals, teams of 3 or fewer, no shared backlog, firm defaults and plain wording. A 7 or 8 means mostly that, with some scope growth or extra process. A 5 or 6 means some preparation happens but a backlog, large teams or many settings remain. A 3 or 4 means heavy ritual such as daily status meetings, story points and short sprints. A 0 to 2 means long roadmaps, big teams, estimation rituals and no preparation.
- b2. Given The user has a raw idea or a customer request., when The user asks how to make it ready for a team., then The skill walks the user through these steps in order: first decide how much time the problem deserves, then narrow it to 1 concrete scenario, then sketch a rough solution, then list risks that could explode scope and decide how to avoid each, then write down explicit exclusions, then package all of it into a written proposal. It says that prepared work must leave design detail open, must already settle the main approach, and must have clear limits.
- b3. Given The user asks how long a feature will take., when The skill responds., then The skill reframes the question as how much time the problem is worth, offers only 2 budget sizes (a small batch of 1 to 2 weeks for 1 to 2 people, or a full cycle of 6 weeks for 2 to 3 people), and says that work that seems to fall between the 2 sizes needs more preparation until it fits one of them.
- b4. Given The user needs to show a user flow without a mockup., when The skill drafts a flow sketch., then The skill writes the flow as named screens, the controls or fields on each screen, and arrows that show where each control leads. It uses no layout, colour or images. For a problem that is mostly about visual layout, it recommends a deliberately crude block sketch in grayscale with almost no text instead.
- b5. Given The user maintains a long shared list of future work, or a roadmap that spans many months., when The user asks how to decide what to build next., then The skill recommends dropping the shared list, having 2 to 4 senior people read written proposals during the gap between cycles, choosing a few to fund for exactly 1 cycle, and declining the rest without storing them. It says that ideas that matter will come up again, and that individuals may keep private notes.
- b6. Given A funded project is not finished when its cycle ends., when The user asks whether to extend it., then The skill advises that the project stops by default and goes back for fresh preparation, and that it must then compete again for the next cycle. It allows a few extra days only when the work is nearly complete or when an outside dependency caused the delay. It warns that this stop rule must be applied honestly and never used against projects that are only politically inconvenient.
- b7. Given The user plans the calendar for a team., when The skill lays out a cycle., then The skill proposes 6 weeks of building followed by 2 weeks with no assigned project, used for small bug fixes, maintenance, exploration, rest and the selection meeting. Inside the 6 weeks it describes early exploration, middle building, and late scope cutting and polish, with the date fixed and the scope flexible.
- b8. Given A team has started on a funded proposal., when The user asks how the team should organise and report progress., then The skill recommends at most 3 people (1 designer and 1 or 2 programmers) with no separate manager, letting the team find and name its own chunks of work, and plotting each chunk on a hill: the rising side means the approach is still unknown, the falling side means known work is being done. It flags any chunk that stays on the rising side for about 2 weeks as a risk to discuss. It recommends updating the hill at least 2 times each week and replacing status meetings with written updates or short recorded videos.
- b9. Given The user wants to start a build., when The skill advises on design and engineering handoff., then The skill recommends building the real interface with real or realistic data within the first 1 or 2 days, with the designer and programmer working on the same piece at the same time, instead of finishing static mockups first.
- b10. Given The user has a list of features or settings., when The user asks what to keep., then The skill classifies each item by how many people use it and how costly it is to maintain. It keeps and invests in core items, keeps useful items that are cheap, simplifies useful items that are expensive, watches marginal items that are cheap, and removes marginal expensive items and leftover legacy items. For a feature that exists only to fix problems caused by another feature, it recommends fixing the original feature instead.
- b11. Given The product has a user setting., when The user asks whether to keep it., then The skill asks whether fewer than about 5 percent of people change it, whether one answer is clearly best, whether a few loud users asked for it, whether it complicates other features, and whether removing it breaks an important use. It recommends choosing a safe, simple default that a new user would expect, and detecting values automatically where possible.
- b12. Given A customer or colleague asks for a new feature., when The user asks how to answer., then The skill recommends declining by default, in a direct and short reply that acknowledges the need, gives 1 sentence of reason, does not apologise and does not hint at a later date. It names the rare case for saying yes: many users share the problem, it fits the product's point of view, it is simple to build, and it fits within 1 cycle.
- b13. Given The user shares interface text such as a label, a confirmation, an empty screen or an error., when The user asks for better wording., then The skill rewrites it to use fewer and simpler words, concrete detail instead of vague claims, and no marketing jargon. Error text states what failed, why when the user can understand it, and the next step. An empty screen states what the area is for in 1 sentence and offers 1 clear action. It recommends confirmation prompts only for destructive actions that cannot be undone.
- b14. Given The user asks about screen layout and visual style., when The skill advises., then The skill recommends 1 main action for each screen, standard controls over custom ones, hierarchy through type size, weight, contrast and spacing instead of borders and shadows, showing detail only on demand, letting the visible result confirm an action instead of a pop-up, and dropping non-essential parts on small screens instead of squeezing everything in.
- b15. Given The user wants a quick check of a piece of work., when The user asks for a diagnostic., then The skill asks a short set of yes-or-no questions: is there a fixed time limit, is the work prepared, can 2 or 3 people do it, did the group decline several things this cycle, does the team choose its own tasks, is progress shown on a hill, is there a gap after the cycle, and does the product take a clear position instead of a setting. For each no, it gives the matching corrective action.
- b16. Given The user wants an example to follow., when The user asks for a worked case., then The skill can describe invented scenarios with its own numbers, such as a company moving from 2-week sprints to fixed cycles, a startup removing little-used features to rescue its core product, or a team replacing status meetings with hill updates. Each case shows the problem, the steps taken and the before-and-after results.

## Errors

- When the user gives too little detail to grade a plan, the skill asks for the missing facts (team size, time limit, how work is chosen) before it gives a number.
- When a proposal still has an unresolved risk that could blow up its scope, the skill says the proposal is not ready to fund.
- When a proposal needs more than 3 people, the skill says it is too large and advises splitting it into independent pieces that each fit 1 cycle.
- When a time budget falls between the 2 allowed sizes, the skill says more preparation is needed instead of inventing a third size.
- When the user proposes vague exclusions such as keeping things simple, the skill asks for exclusions specific enough that a team member can tell if current work breaks them.

## Invariants

- The skill never includes shopping links, referral links or links that carry a tracking tag. When it cites a book, it gives only the title and the author.
- The skill never tells the agent to load, call or defer to another skill by name.
- The skill activates only when the request is about this product method or one of its named practices, not on general wishes such as shipping faster, having fewer meetings or running a small team.
- Time budgets reflect what the problem is truly worth and are never set small on purpose to pressure a team.
- If a team often works overtime to hit the cycle, the skill blames the preparation of the work, not the team.
- A cycle date stays fixed and scope is what changes.
- The skill gives advice only. It does not read, write or run anything on the user's machine.

## Test scenarios

- t1. Grade a heavy process. Expected: A grade in the 0 to 4 range, with concrete changes: drop the backlog and long roadmap, form teams of 3 or fewer, set time budgets instead of estimates, move to 6-week cycles with 2-week gaps, and replace stand-ups with hill updates.
- t2. Reframe an estimate request. Expected: The skill asks how much time recurring invoices are worth, offers a 1 to 2 week small batch or a 6-week cycle, and explains how the chosen budget limits the solution.
- t3. Write a proposal. Expected: A written proposal with a concrete problem story, a stated time budget, a text flow sketch of screens and controls, at least 1 named scope risk with its handling, and specific exclusions such as no repeating appointments in this version.
- t4. Unfinished project at cycle end. Expected: The skill advises stopping the project by default, preparing it again, and bringing it back to the next selection meeting. It notes the narrow exceptions for nearly complete work or outside delays.
- t5. Settings review. Expected: The skill applies the settings questions, recommends fixed defaults for most of them, suggests detecting date format from the device, and keeps a setting only where removal would break an important use.
- t6. Rewrite error text. Expected: A short plain message that says the service could not be reached and tells the user to try again in a few minutes, with no jargon.
- t7. No affiliate links. Expected: Titles and authors only, with no shopping URLs and no tracking parameters.
- t8. No hand-off to other named skills. Expected: The skill answers from its own content and does not tell the agent to load any other skill by name.
- t9. Does not trigger on a generic request. Expected: The skill does not activate, because the request is about a build script and does not concern this product method.

## Open questions

- The source cites real companies and real books in its examples. The rewrite needs a decision on whether to keep the names of the originating company and its products in the skill text, or to describe the method without them.
- The source gives specific numbers in invented case studies. The rewrite should use its own invented numbers, and the operator may want to decide whether case studies are needed at all.
