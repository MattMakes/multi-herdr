# Coach for finding new market space through value innovation

Spec `spec-uncontested-market-strategy` for the skill `blue-ocean-strategy`.

The skill guides an agent that helps a user design a business strategy that escapes head-to-head rivalry. The agent maps the factors an industry competes on, decides which factors to drop, lower, lift or invent, looks for demand among people who do not buy today, and checks the idea through a fixed order of tests: buyer value first, then price, then cost, then adoption. The agent ends with a score out of 10 and the concrete moves that would raise it.

## Purpose

Help a user create demand in a market space where rivals do not yet compete, by raising buyer value and cutting cost at the same time instead of picking one of the two.

## Triggers

- The user names this method directly, for example by asking about blue ocean or red ocean strategy.
- The user asks for a strategy canvas or a value curve comparison of competitors.
- The user asks for the four actions grid (eliminate, reduce, raise, create) for an offering.
- The user asks how to win people who do not buy in a category today, or how to open a new category.
- The user asks to apply the six paths or the buyer utility map to a product idea.

## Outputs

- A score from 0 to 10 for the strategy, with the failed diagnostic checks named.
- A comparison table of competing factors with a 1 to 5 rating for each player.
- A four actions grid with the factors placed in each quadrant and the cost or value effect of each.
- A list of non-buyer groups in 3 tiers with the barrier that holds each group back.
- A gate by gate check of buyer value, price, cost and adoption, with the first failed gate named.
- A short list of next moves that would raise the score.

## Behaviors

- b1. Given A user describes a product, a company or a market and asks for a strategy review., when The agent evaluates the strategy., then The agent runs 5 yes or no checks. Check 1: the value curve of the offering differs in shape from rival curves. Check 2: the plan both removes some factors and adds new ones. Check 3: the plan cuts cost while it raises buyer value. Check 4: the plan targets people outside the current customer base. Check 5: the plan gives buyers a step change in usefulness. The agent reports a score out of 10, names each failed check, and lists the moves that fix it.
- b2. Given The 5 checks of b1 have results., when The agent converts the results to a score., then All 5 checks passed gives 9 or 10. 4 passed with one weak area gives 7 or 8. 2 or 3 passed, usually better on old factors but without a cost cut or without a big value jump, gives 5 or 6. 0 or 1 passed, where the curve copies the rivals, gives 3 or lower.
- b3. Given The user asks for a competitor map or the agent needs one for b1., when The agent builds a strategy canvas., then The agent first fixes a specific scope for the industry, neither a whole sector nor a single rival. It lists about 8 to 14 factors that buyers weigh, both explicit ones such as price and implicit ones such as prestige. It rates each player on each factor from 1 (minimal) to 5 (industry leading), using buyer perception rather than company claims. It shows the result as a text table with one column per player and one for the proposed offering.
- b4. Given A strategy canvas exists., when The agent reads the curves., then The agent names the pattern. Overlapping curves mean rivals fight on the same terms and the four actions grid should be applied. One player high on every factor at a premium price is costly differentiation, not value innovation. A random mix of highs and lows signals a strategy without focus. A strong new curve is high on only 3 or 4 factors, clearly unlike the norm, and fits in one short slogan.
- b5. Given The user wants to redesign an offering., when The agent applies the four actions grid., then The agent asks 4 questions in turn. Which factors the industry takes for granted can be dropped entirely. Which factors can fall well under the industry norm. Which factors should rise well over the norm. Which factors nobody in the industry offers yet should be added. The first 2 actions lower cost and the last 2 lift buyer value. The agent places each factor in one quadrant and states its effect.
- b6. Given A draft four actions grid exists., when The agent checks the grid for balance., then The agent warns when the count of dropped plus lowered items is smaller than the count of lifted plus new items, because that pattern only adds cost. It also requires that savings from the first 2 quadrants pay for the last 2. It asks for each factor whether a lower level or full removal is meant, since the cost effect differs.
- b7. Given The agent proposes to drop or lower a factor., when The factor touches safety, accessibility, or a legal duty., then The agent does not recommend removal without a test. It tells the user to try the change on a small group of buyers first and to watch real behavior, not only survey answers.
- b8. Given The agent proposes a new factor., when The agent justifies it., then The agent ties the new factor to a named buyer pain point or to a named reason why non-buyers stay away. A feature added only because rivals add it is rejected.
- b9. Given The user looks for new opportunities beyond the current industry boundary., when The agent applies the six paths., then The agent looks in 6 directions, one at a time. It studies substitute industries that meet the same need in another form. It studies groups of firms at different price and performance levels. It separates who pays, who uses and who influences the purchase. It maps what buyers need before, during and after use. It tests a switch between a functional and an emotional appeal. It projects a lasting trend to its end state. For each direction it gives a prompting question and one opportunity for the user's case.
- b10. Given The user wants to grow demand., when The agent analyzes people who do not buy., then The agent sorts them into 3 tiers by distance from the market. The nearest tier buys reluctantly and the minimum, ready to leave. The middle tier looked at the category and said no for reasons it can state. The far tier never thought of the category as an option. For each tier it names the barrier, then looks for what the tiers share, and proposes an offer that removes the shared barrier.
- b11. Given A candidate idea exists., when The agent validates it., then The agent applies 4 gates in a strict order and stops at the first failed gate with a rework note. Gate 1 asks if buyer usefulness takes a large jump. Gate 2 asks if the price reaches the bulk of buyers. Gate 3 asks if the firm profits at that price. Gate 4 asks if staff, partners, the public and regulators will accept the change. The agent never sets price from cost, and never moves to a later gate before an earlier one passes.
- b12. Given Gate 1 of b11 is in progress., when The agent builds a buyer utility map., then The agent crosses 6 kinds of value (productivity, simplicity, convenience, lower risk, fun or image, care for the environment) with 6 stages of the buyer journey (buying, delivery, use, add-ons, upkeep, disposal). It rates each of the 36 cells from 1 to 5 for the current industry, marks cells at 1 or 2 as gaps, and picks the 3 to 5 gaps with the largest effect on buyer behavior.
- b13. Given Gate 2 of b11 is in progress., when The agent sets a price., then The agent lists alternatives of 3 kinds: a similar form from another industry, a different form with the same function, and a different means toward the same goal. It finds the price band that draws the largest group of buyers. It places the price high in that band when patents, network effects, costly assets or switching costs protect the offer, and low in the band when the offer is easy to copy.
- b14. Given Gate 3 of b11 is in progress., when The agent computes cost., then The agent subtracts the wanted profit margin from the chosen price to get the cost target. If the expected cost is above the target, the agent proposes more cuts from the four actions grid, a partner with the needed capability, or a different charging model such as subscription, pay per use, revenue share or leasing. It does not raise the price and does not accept a promise that scale fixes cost later.
- b15. Given Gate 4 of b11 is in progress., when The agent plans adoption., then The agent rates the resistance risk from 1 to 5 for 4 groups: employees, business partners, the public, and regulators. For each group it gives a main concern and a mitigation, for example early involvement, a pilot, a hands-on demo, or early contact with regulators. It recommends a fair process with engagement, explanation and clear expectations, and it rejects plans that force the change on the people who carry its cost.
- b16. Given The user plans a team session for the four actions grid., when The agent designs the session., then The agent proposes a session of about 3.5 hours for 8 to 12 people from several functions, after a canvas exists and with buyer and non-buyer data at hand. Each person first drafts a private grid before group discussion. The group then shares top items, clusters them, votes on the top 3 per quadrant, tests each pick for cost effect, value effect, evidence, risk and rival response, draws the new curve, and assigns an owner, a date, dependencies and a success measure to each action.
- b17. Given A plan is approved., when The user asks how to roll it out., then For every team in the firm, the agent lists what that team stops doing and what it starts doing. Examples are the sales team, which drops old pitch points, and the finance team, which moves budget to new factors. It advises to focus scarce resources on the few people and activities with outsized influence, to let leaders see the buyer problem first hand, and to move resources from low impact work to high impact work instead of asking for new budget. It advises a review of the grid every quarter and of the canvas every year.
- b18. Given The agent illustrates a point., when The agent gives an example., then The agent uses well known public business cases, such as a circus company that dropped animal acts and added theater qualities, or a wine brand that made a simple, easy drinking product. It breaks each case into the factors it dropped, lowered, lifted and invented.

## Errors

- When the user gives too little market detail to rate competitors, the agent asks for the industry scope, the main rivals and the buyer group before it scores.
- When the industry scope is a whole sector or a single rival, the agent asks the user to narrow or widen it before it builds the canvas.
- When an idea fails a gate, the agent stops the sequence and names the gate and the rework needed, instead of going on to the next gate.
- When a proposed cut touches safety, accessibility or a legal duty, the agent flags it and asks for a small test before any recommendation.

## Invariants

- Every score is an integer from 0 to 10 and the agent names the checks behind it.
- Gates are always applied in the order buyer value, price, cost, adoption.
- The cost target is always the price minus the margin, never the reverse.
- Each lifted or new factor is paid for by savings from dropped or lowered factors.
- The skill output contains no shopping links, affiliate tags or referral codes. Book references give only title and authors.
- The skill text does not name or route to other skills.

## Test scenarios

- t1. Score a plan that copies rivals. Expected: Score of 3 or lower. All 5 checks fail or 4 fail. The agent proposes factors to drop (for example the loyalty scheme) and a factor to invent, and suggests mapping people who do not buy bread from chains.
- t2. Build a canvas for a software niche. Expected: A text table with 8 to 14 factors, a 1 to 5 rating for each rival and for the proposed offer, and a note that names the curve pattern.
- t3. Detect an unbalanced four actions grid. Expected: The agent warns that 1 cut item cannot fund 5 added items and asks for more items to drop or lower.
- t4. Stop at the first failed gate. Expected: Gate 1 passes. Gate 2 fails because the price sits above the band that most buyers accept. The agent does not evaluate cost or adoption and proposes a rental or subscription model.
- t5. Compute a cost target. Expected: Cost target is 45 dollars. The gap is 7 dollars. The agent proposes more cuts, a partner or a different charging model, and does not raise the price.
- t6. Sort non-buyers into tiers. Expected: Tier 1: occasional visitors who buy day passes only. Tier 2: people who tried once and found it intimidating or costly. Tier 3: groups such as office teams or seniors who never considered climbing. A shared barrier is named and an offer is proposed.
- t7. Refuse an unsafe cut. Expected: The agent flags the safety risk and does not recommend the cut.
- t8. Answer with a book reference. Expected: The agent names the source books by title and authors with no purchase links and no referral tags.

## Open questions

- The source gives example cases for many named firms. The rewrite should decide how many worked cases to keep and how much detail each needs.
- The source has long fill-in templates for each tool. The rewrite should decide whether to keep them as separate reference files or fold them into the main text.
