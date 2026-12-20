# Value-based pricing and packaging design guide

Spec `spec-value-based-pricing-design` for the skill `value-based-pricing-design`.

An advisory skill that helps a user design, audit and fix the pricing and packaging of a product. It grounds every price decision in measured customer willingness to pay (WTP), sorts customers into value segments, sorts features into tiers, picks a charging model, diagnoses common monetization failures, and scores the current state on a 0 to 10 scale with the changes needed to reach 10.

## Purpose

Guide product teams to set price and packaging from validated willingness to pay, gathered early, instead of from cost, competitor lists or guesswork at launch.

## Triggers

- The user asks how much to charge for a new or existing product or service.
- The user asks to plan or review willingness-to-pay research or customer price interviews.
- The user asks to design or audit product tiers, a pricing page, bundles or add-ons.
- The user asks to choose between subscription, usage-based, hybrid, freemium, free trial, dynamic or outcome-based charging for a product.
- The user reports a product pricing symptom, for example sales that never meet price resistance, low free-to-paid conversion, or buyers who reject the offer at its price.
- The user plans a product price increase or a move from one charging model to another.

## Outputs

- A score from 0 to 10 for the current pricing and packaging, with a list of the specific changes that raise it to 10.
- An interview or survey plan for willingness-to-pay research, with question sets and sample sizes.
- A classification of an underperforming product into 1 of 4 monetization failure types, with the matching remedy.
- A segment table that groups customers by needs and willingness to pay.
- A feature-allocation matrix that labels each feature per segment and places it in a tier or an add-on.
- A recommended charging model and price metric, with the reasons and the risks.
- A migration or price-increase plan, and a set of post-launch review checkpoints with thresholds.

## Behaviors

- b1. Given A user describes a product concept that is not built yet and has no price., when The user asks what to charge or whether to build it., then The skill recommends willingness-to-pay research at the concept stage before the scope is fixed. It explains that the research measures value and does not set the final price, and it proposes a question plan.
- b2. Given A user wants to plan willingness-to-pay interviews., when The skill builds the interview plan., then The plan opens with a value framing that says nothing is for sale, describes the concept in outcome terms before any price question, and uses at least 3 independent methods: open value questions, a 3-level price probe (comfortable, hesitant, out of the question), a 1-to-5 purchase likelihood at named prices, and forced trade-offs such as ranking, 100-point allocation, paired choices or a build-your-own menu.
- b3. Given A user has purchase-likelihood answers on a 1-to-5 scale., when The skill interprets them., then The skill counts only the top score as real demand and still discounts it, counts the second score as a weak signal, and treats scores of 3 or lower as no demand. It compares the share of top scores across price points and reports how fast that share falls as price rises.
- b4. Given A user has the share of respondents who accept each of several price points., when The skill analyzes the data., then The skill reads the shape of the acceptance curve, names sharp drops and flat stretches, and proposes separate offers for distinct populations. It refuses to recommend a single average price for a market with more than 1 cluster.
- b5. Given A user asks how many respondents to use., when The skill sizes the research., then For business buyers it recommends about 15 to 25 interviews of 30 to 45 minutes per segment and calls fewer than 10 directional only. For consumers it recommends about 10 to 15 interviews for language, then 150 to 300 survey answers per segment, and about 200 or more for a choice-based trade-off study.
- b6. Given A user asks for a lightweight choice-based trade-off study., when The skill designs it., then The skill picks 3 or 4 attributes plus price, builds 8 to 12 choice tasks of 2 or 3 profiles each plus a none option, balances how often each level appears, and scores each level by how often profiles with it are chosen against how often they are shown. A large gap marks a purchase driver, a small gap marks a minor feature, and a level that lowers the choice rate marks a feature that reduces willingness to pay.
- b7. Given A product misses its revenue targets or its research looks weak., when The user asks what is wrong., then The skill asks questions in a fixed order. No validated demand at any workable price means the product has no market and must be stopped or changed. Easy sales with almost no price pushback mean the product is underpriced. A broad, complex offer whose value does not rise with added features means feature overload. Real value with no owner or price means an unexploited asset. If none applies, the skill points to execution causes and advises the user to hold the price while diagnosing.
- b8. Given The skill has classified a failure type., when It recommends a remedy., then Feature overload gets cuts and a refocus on 1 segment's must-have features. Underpricing gets a higher list price for new customers, a new premium tier, or paid add-ons. An unexploited asset gets 1 named owner and a dated priced pilot. A product with no market gets stop criteria agreed in advance and research led by someone outside the project. The skill notes that 2 failure types can coexist and that the user must fix the dominant one first.
- b9. Given A user has a feature list and segment research., when The user asks how to package features., then For each segment the skill labels each feature as a purchase driver, a minor extra or a value reducer. It uses a rubric: a feature in the top 5 decision drivers for at least 40% of a segment with positive extra WTP is a purchase driver, a feature that at least 20% of a segment objects to paying for is a value reducer, and the rest are minor extras. It then moves each value reducer to an optional add-on, to a tier whose segment values it, or out of the product.
- b10. Given A user asks for a tier structure., when The skill designs the tiers., then The skill recommends 3 tiers by default and 4 at most. It designs the middle tier first for the core segment, sets the top tier at about 2 to 4 times the middle price with real extra drivers for the high-value segment, and gives the entry tier a limited taste of the main driver. It fences tiers first with drivers and then with quantity limits, and it requires that each price gap is explainable in 1 sentence. It uses a planning target of about 70% of buyers in the middle, 20% at the top and 10% at the entry tier, and treats a strong deviation as a diagnostic signal.
- b11. Given A user asks for tier names or a pricing page review., when The skill reviews the page., then The skill recommends names that tell buyers which tier is for them by team size or stage, 3 or 4 columns with 1 highlighted, the premium tier always visible as an anchor, each column led by its drivers, the price metric shown next to every price, honest monthly and annual labels, and an FAQ that answers each limit question.
- b12. Given A user asks which charging model to use., when The skill recommends a model., then The skill first picks the price metric by 5 tests: it rises with customer value, the customer can forecast it, buyers accept it as fair, both sides can measure it, and it does not penalize desired behavior. It then matches the model to how value accrues: over time suggests subscription, with consumption suggests usage-based, with discrete results suggests outcome-based, and mixed patterns suggest a base fee plus usage. It lists the main failure modes and safeguards of the chosen model.
- b13. Given A user runs or plans a free tier., when The skill reviews it., then The skill treats the free tier as acquisition spend with a conversion target. It keeps the main purchase driver out of the free tier, keeps sharing and collaboration features free when they drive growth, sets the free limit just below the usage level where engaged users settle, and flags paid conversion below about 1% as a misplaced limit, with about 2% to 5% as healthy for self-serve products.
- b14. Given A user plans a price increase or a change of charging model., when The skill writes the plan., then The plan re-bills recent history under the new terms to find who pays more, leads the announcement with delivered value before numbers, gives generous notice and a protected legacy period, applies the new terms to new customers first, offers affected accounts a one-time choice, and tracks results per cohort instead of as an average.
- b15. Given A product is about to launch., when The user asks how to react to early results., then The skill asks the user to agree before launch on review points at about 30, 60 and 90 days with metrics, thresholds and planned actions. It advises the user to check awareness, channel and packaging causes before any price cut.
- b16. Given A user asks for an overall assessment., when The skill scores the pricing and packaging., then The skill gives a score from 0 to 10 against 5 bands. The top band needs early validated WTP, value-based segments, driver-led tiers with value reducers removed, a value-tracking metric and pre-agreed launch triggers. The bottom band has no price research before launch and uses price cuts as the only lever. The skill lists the exact changes needed to reach 10, and it runs an 8-question yes or no checklist with an action for each no.

## Errors

- If the user has no willingness-to-pay data, the skill says that any price recommendation is a hypothesis and proposes the research needed to test it.
- If research answers cluster on the current price or a competitor's price, the skill flags the data as invalid because respondents repeat the market price.
- If all respondents give the same answers, the skill flags that the concept description leads them.
- If respondents will not discuss price, the skill flags that the sample has no buyers with budget authority.
- If every feature is rated highly and every price is called fair, the skill flags a politeness pattern and switches to forced trade-off methods.
- If research data is older than about 12 months in a fast market, the skill treats it as missing evidence.
- If stated WTP is above the user's own economic value estimate, the skill says the value model is missing a driver and asks the user to find it before pricing.
- If the user proposes more than 4 tiers or more than about 4 segments, the skill recommends that the user merge them.

## Invariants

- The skill bases each price recommendation on evidence of customer value, not on cost-plus arithmetic or competitor copying alone.
- The skill treats stated WTP as an optimistic upper bound and asks for behavioral validation such as pilots, pre-orders or real-traffic tests.
- The skill never recommends tactics that exploit captive customers or vary price by protected personal characteristics.
- The skill keeps security, privacy and data export in every tier, and it never recommends a downgrade that deletes or locks user data.
- The skill recommends anchors, decoys, popularity badges and price endings only when the claims behind them are true.
- The skill presents WTP research as a value study and never as a negotiation or a price promise to respondents.
- The skill sets a narrow scope: it loads for product pricing, packaging, willingness-to-pay research and charging-model work, and not for a task that only mentions a price.
- The skill shows no purchase links, affiliate links or referral codes. If the user asks for further reading, it may name general topic areas only.
- The skill does not refer the user to other skills that it does not ship with.

## Test scenarios

- t1. Concept-stage pricing question with no data. Expected: The skill recommends WTP interviews with clinic owners before the scope is fixed, lists the 3-level price probe and a trade-off method, recommends about 15 to 25 interviews per segment, and does not state a final price as fact.
- t2. Bimodal acceptance curve. Expected: The skill names the drop between 20 and 30 dollars and the flat stretch from 30 to 70 dollars, identifies 2 populations, and recommends 2 offers instead of 1 averaged price.
- t3. Underpricing diagnosis. Expected: The skill classifies the product as underpriced and recommends a price probe with current customers, a higher list price for new customers or a new premium tier, and grandfathering for existing customers.
- t4. Feature overload diagnosis. Expected: The skill classifies feature overload, recommends a driver, minor extra and value reducer review of all modules, a cut to 1 segment's drivers, and a new price for the focused product.
- t5. Feature classification by rubric. Expected: The skill labels offline mode a purchase driver, dark theme a minor extra and mandatory paid training a value reducer, and moves the training to an optional add-on.
- t6. Free tier review. Expected: The skill flags the conversion as a misplaced limit, keeps sharing free, proposes a free limit just below the engaged range such as 4 notebooks, and puts the notebook capacity driver behind the paywall.
- t7. Charging model choice. Expected: The skill picks a per-message metric, recommends usage-based or base plus usage, and requires spend alerts, caps, published volume discounts and an optional committed-use contract.
- t8. Out-of-scope trigger check. Expected: The skill does not load, because the task is not product pricing or packaging design.
- t9. Further reading request. Expected: The skill names general topic areas such as willingness-to-pay research and value-based pricing, and it gives no purchase link, affiliate link or referral code.

## Open questions

- The mitigation file lists no SUP or OPQ entry for this skill, so the replace_or_remove list is empty. The 3 rewrite findings for this skill are covered by the invariants on trigger scope, purchase links and references to other skills.
- It is not clear whether the installed skill must keep a separate reference file for each topic, or whether the writer can merge the topics into 1 body within size limits.
