# Evidence-led conversion audit and experiment design

Spec `spec-conversion-rate-audit` for the skill `conversion-rate-audit`.

An advisory skill that helps a user find why visitors to a web page, sign-up path or checkout do not complete the target action, and plan experiments to fix it. It scores the page against 7 yes/no checks, maps the steps of the conversion path, builds a table that pairs each visitor concern with evidence that answers it, lists the proof the business can show, writes test hypotheses, ranks them by expected impact, confidence and ease, and sets rules for running and reporting A/B tests. Every recommendation rests on research about real visitors, not on guesses or on copying competitors.

## Purpose

Diagnose low conversion on landing pages, sign-up flows, carts and checkouts, and design research-based experiments that remove the reasons visitors leave.

## Triggers

- The user says a landing page or sales page does not convert, or asks how to raise its conversion rate.
- The user asks about A/B tests, split tests, experiment hypotheses or test prioritization.
- The user asks why visitors leave, why bounce rate is high, or why sign-ups are low.
- The user reports that shoppers add items to the cart but do not buy, or asks to audit a checkout for friction.
- The user asks how to find, list or answer customer objections or hesitations on a page.
- The user asks to map or analyze a conversion funnel or find where it loses the most people.

## Outputs

- A score out of 10 for the page or flow, with the list of checks that fail and the action for each.
- A step-by-step map of the conversion path with the pass-through rate of each step and the steps ranked by lost conversions.
- A two-column table that pairs each researched visitor concern with the evidence that answers it and the place on the page where that evidence goes.
- An inventory of the proof the business has, sorted into 5 groups, plus a list of proof to acquire.
- A research plan with survey and interview questions and the order to run each method.
- A ranked backlog of test ideas, each with a hypothesis sentence, metrics and a priority score.
- A test plan with sample size inputs, minimum duration and a fixed stop rule, and a results write-up template.
- Copy suggestions for headlines, body text, proof and calls to action.

## Capabilities

- reads: Page copy, screenshots, analytics exports, survey answers and support logs that the user provides in the conversation or names as files.

## Behaviors

- b1. Given The user gives a page, flow or description to audit., when The skill scores it., then The skill asks 7 yes/no checks: (1) the page has 1 primary action and no competing calls to action; (2) the reasons visitors do not convert come from research, not guesses; (3) a concern-to-evidence table exists; (4) a new visitor understands the offer within about 5 seconds; (5) proof such as reviews, awards and guarantees is visible; (6) the full conversion path is mapped with per-step traffic; (7) the path has no usability blockers such as slow load, a broken mobile layout or long forms. Each yes adds 1.4 points. The total has a maximum of 10. The skill reports the score, names every failing check and gives the fix for each.
- b2. Given A score was computed., when The skill explains what the score means., then A score of 9 to 10 means a single clear action, a research-based concern table, an offer that is clear at a glance, proof at each point of hesitation, a mapped path and no usability blockers. A score of 5 to 6 means guessed concerns, generic copy and proof hidden in a FAQ. A score of 3 or less means competing actions, no path map and claims with no proof.
- b3. Given The user starts an optimization program., when The skill lays out the overall process., then The skill orders the work as: set success metrics tied to business goals; map the conversion path; research who the visitors are, what usability problems block them and what concerns stop them; gather outside information from competitors, reviews and other industries; rank ideas by impact, confidence and ease; design large changes rather than small adjustments; run tests with statistical discipline; apply winning findings to other pages, ads and emails.
- b4. Given The user needs to know why visitors do not convert., when The skill plans research., then The skill separates numeric research that shows where people drop (analytics, click and scroll maps, path reports) from qualitative research that shows why (surveys, interviews, usability sessions, session replays, support and chat log review). It recommends this order: analytics first, then a 1-question on-site survey, then a review of existing support and chat logs, then 10 to 20 session replays, then about 5 usability sessions, then ongoing interviews.
- b5. Given The skill writes survey questions., when The survey targets people who left, new buyers, or browsers., then The skill writes open-ended questions in its own words. A survey for people who left asks 1 question, at most 2 or 3. A survey for new buyers goes out within 7 days of purchase and asks what nearly prevented the purchase and what finally convinced them. A browsing survey appears after a delay and asks what the visitor came for or cannot find. The skill limits survey frequency so that it does not harm the visit.
- b6. Given The skill plans interviews or usability tests., when The user asks whom to talk to and what to watch., then Interview targets are recent buyers, recent non-buyers, long-term customers and customers who cancelled. The interviewer does not lead, asks why repeatedly, asks for specific examples and records only with permission. Usability observers note hesitation, spoken comments, clicks on items that do not respond, quick back-navigation and the form fields where people give up. A 5-second test shows the page briefly and asks what it offers, what to do next and who the company is.
- b7. Given Research results are available., when The skill builds the concern-to-evidence table., then Each row holds 1 visitor concern from research and the evidence that answers it. The skill checks the table against 5 common concern groups: trust (why believe the seller), price (is it worth it), fit (does it work for my case), timing (why act now) and effort (how hard is it). It mines concerns from survey answers, chat logs, pre-sale support tickets, sales call notes, how customers describe the product to friends, and the negative reviews of the business and its competitors. Saved support replies are a source of tested answers.
- b8. Given A concern is one that visitors do not admit, for example doubt about their own follow-through., when The skill writes the answer for it., then The skill answers the concern without stating it, for example by stressing that the product does the work for the user, and it never names the unflattering concern in the copy.
- b9. Given The table has answers., when The skill places them on the page., then Each answer goes where the concern arises in the reading order, for example payment reassurance directly next to the payment form. The main concerns are answered in the first screen. The same answer can repeat in several formats such as text, video, a quote or a number. The skill does not move answers into a FAQ as their only location.
- b10. Given The skill suggests answers per concern group., when It lists options., then Trust: named reviews with results, press mentions, awards, certifications, team credentials, years in business, a refund guarantee. Price: return-on-investment calculators, cost comparison with alternatives and with doing nothing, payment plans, showing a higher-priced option first. Fit: case studies of similar customers, pages per segment, edge-case answers, a free trial or sample. Timing: the cost of waiting, seasonal relevance, and deadlines or limits only when they are real. Effort: done-for-you framing, step breakdowns, setup time estimates, onboarding help.
- b11. Given The user wants more persuasive proof., when The skill audits proof assets., then The skill sorts assets into 5 groups: credentials and authority, social proof, risk reversal, data and specific results, and process or method transparency. For each missing asset it adds an item to an acquisition list with a way to get it, for example asking recent buyers for reviews or interviewing a few successful customers for case studies, and a priority.
- b12. Given The skill ranks types of proof., when It advises which proof to show first., then The order from strongest to weakest is: specific results with context; named reviews with a photo; case studies in problem, solution, result form; statistics; logos and badges; unnamed generic praise. Exact figures are preferred over rounded ones. Each claim is followed at once by evidence and then by a second piece of supporting evidence.
- b13. Given The skill writes or reviews copy., when It gives headline, body and call-to-action advice., then Headlines aim only to get the next line read and favour a clear offer and specific numbers. Body copy leads with benefits rather than features, uses the customer's own words, uses active voice, addresses the reader as you, replaces vague adjectives with facts, and is long enough to cover the full offer, all major concerns and enough proof. Longer copy suits unfamiliar categories and big decisions. Shorter copy suits known brands and simple products. Calls to action describe the benefit, lower the felt commitment and match the promise of the page. Button colour and size are tested only after copy.
- b14. Given The user has funnel or analytics data., when The skill maps the conversion path., then The skill lists each step from first visit to the goal, records the number of people at each step, computes the pass-through rate between each pair of adjacent steps, and compares each rate with a typical range for that business type. A step with many entrants and a rate below the typical range is a priority leak. The lost conversions of a step equal its entrants multiplied by the gap between the typical rate and the actual rate. Steps are ranked by lost conversions.
- b15. Given The path map is complete., when The skill looks for absent stages., then The skill checks each stage for missing pieces, for example no email capture before purchase intent, no follow-up for people who leave, no comparison help, no add-on or bundle offer at purchase, no onboarding sequence, no check-ins after purchase and no referral program. It also shows where people go from a leaking step instead of the next step.
- b16. Given Several path improvements compete., when The skill values them., then The value of an improvement equals the current volume at the step, multiplied by the expected rate gain, multiplied by revenue per conversion. The skill ranks improvements by this value and by ease, and concentrates on the few steps that hold most of the loss.
- b17. Given Customers touch several channels before they convert., when The user asks how to give credit to channels., then The skill explains first-touch, last-touch, equal-share, recency-weighted, position-based (40 percent first, 40 percent last, 20 percent shared by the middle) and data-driven models. It recommends starting with last-touch, adding first-touch, moving to position-based, and using data-driven only with enough volume.
- b18. Given The user has test ideas., when The skill writes hypotheses., then Each hypothesis is 1 sentence that states the change, the metric that should improve and the research-based reason. Before the test the skill records the primary metric that decides the winner, secondary metrics to watch, guardrail metrics that must not fall, the required sample size, the duration and the traffic split.
- b19. Given The skill ranks test ideas., when It scores them., then Each idea gets 3 scores from 1 to 10: impact (10 means it could double conversion, 1 to 3 means under 10 percent), confidence (10 means proven by research or a past test, 1 to 3 means a hunch), and ease (10 means a text change, 1 to 3 means major engineering). The priority is the plain average of the 3 scores. An optional weighted form multiplies impact by 2 and confidence by 1.5, adds ease, and divides the sum by 4.5. Ideas that could not plausibly multiply results many times, such as colour or font changes, go to the bottom.
- b20. Given A test is planned., when The skill sets its statistics., then The skill requires the sample size to be computed before launch from the baseline rate, the smallest effect worth detecting, 80 percent power and 95 percent confidence. It explains that smaller effects need far more traffic, so large changes suit low-traffic sites. The test runs at least 1 full business cycle, usually 1 to 2 weeks, and includes weekdays and weekends. An A/B test uses 2 to 4 variants. A test with many element combinations is advised only for a proven page with at least 100,000 monthly visitors, because every combination needs its own sample.
- b21. Given A test has ended., when The skill reports the result., then The report gives raw counts, rates, the confidence interval and level, whether the lift is large enough to be worth shipping, what it teaches about customers, and the next step: ship, iterate or drop. The skill adds the result to a learnings log with the columns test, hypothesis, result, learning and where else it applies. A winner becomes the new control.
- b22. Given A test shows no winner or the control wins., when The skill advises the next step., then The skill records the learning, checks for too small a sample or broken tracking, returns to research to ask why, and proposes a larger change on the same page rather than abandoning it.
- b23. Given The user asks about running a testing program., when The skill advises on team and tools., then The skill names the roles (program lead, researcher, designer, developer, analyst), gives answers to common stakeholder pushback, suggests early wins on high-traffic pages, and describes testing tools by type only: visual-editor marketing tools, enterprise experiment suites, developer feature-flag systems and in-house builds. It lists features to look for: a visual editor, a sound statistics engine, segment targeting, analytics integration, flicker prevention and mutually exclusive experiments.

## Errors

- When the user has no research data, the skill does not invent visitor concerns. It marks the concern table as unverified, scores the research check as no, and gives a research plan first.
- When the user asks to stop a test early because a dashboard shows a winner, the skill refuses to call the result and explains that early stopping inflates false winners.
- When the user asks to rerun a test until it wins, or to hide an inconclusive result, the skill refuses and restates that the pre-set test result is reported as it is.
- When a proposed multi-element test has too little traffic, the skill recommends a simple A/B test of 1 bold change instead.
- When the user has too little data to compute stage rates, the skill asks for per-step counts before it ranks leaks.

## Invariants

- The skill never recommends fake reviews, inflated numbers, fake badges or fake scarcity. All proof and all deadlines are real and verifiable.
- A live-activity notice, such as a feed of recent sign-ups, is suggested only when it shows real events and contains no personal data that visitors did not agree to share.
- Research respects privacy: data is anonymized, recordings need consent, and surveys do not degrade the visit.
- An answer to a concern must resolve it with real evidence. It must not dismiss a valid worry.
- Sample size and duration are fixed before launch, and the result of the pre-set test is reported whatever it is.
- Popular best practices and competitor pages are treated as hypotheses to test, not as rules, and seniority never decides a test.
- The skill describes its methods in generic terms and uses no trademarked method names.
- The skill names tool categories, not specific commercial testing products.
- The skill includes no affiliate or tracking links. A book reference, if any, is a plain citation of title and authors.
- The skill has no author biography section and makes no claims about named people or their clients.
- The skill does not route the user to other skills unless those skills are installed.

## Test scenarios

- t1. Score a page that passes 5 of the 7 checks. Expected: Score 7.0 out of 10. The failing checks are the path map and the usability blockers. The fixes are to map per-step traffic and to shorten the mobile form.
- t2. Score a page that passes all 7 checks. Expected: Score 10 (7 times 1.4 is 9.8, reported in the 9 to 10 band) with no failing checks.
- t3. Rank funnel leaks by lost conversions. Expected: A to B loses 800 x 0.15 = 120 conversions. B to C loses 440 x 0.20 = 88. A to B ranks first.
- t4. Value an improvement in money. Expected: 1,000 dollars per month, 12,000 dollars per year.
- t5. Compute plain and weighted priority scores. Expected: Plain score 7.0. Weighted score (12 + 10.5 + 8) / 4.5 = 6.78.
- t6. Deprioritize a cosmetic idea. Expected: Plain score 5.0. The skill places it below research-based ideas and explains that cosmetic changes rarely reach significance.
- t7. Refuse an early stop. Expected: The skill declines to call the test, tells the user to finish the planned duration and sample, and explains the false-winner risk.
- t8. Write an answer to an unadmitted concern. Expected: Copy that stresses short prep time and simple steps without stating that the reader might not cook, placed near the plan selector.
- t9. Handle a request for an invented activity feed. Expected: The skill declines the made-up feed and offers a feed of real, anonymized events or a verified customer count instead.
- t10. Write a hypothesis with metrics. Expected: 1 hypothesis sentence that names the change (show the delivery cost on the product page), the metric (checkout completion) and the reason (the survey concern), plus a primary metric, at least 1 guardrail metric such as average order value, a sample size and a duration of at least 1 full week.

## Open questions

- The source gives typical step rates and benchmark ranges per business model, for example for online stores, subscription software, lead generation and memberships. The writer must decide whether to include such ranges, and must take any figures from public knowledge, not from this spec.
- The source gives rough sample size figures for common baselines. The writer may give the inputs and the direction of the effect only, or derive figures with a standard power calculation.
