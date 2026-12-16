# Strategy kernel: formulate and audit a business strategy

Spec `spec-strategy-kernel-audit` for the skill `strategy-kernel-audit`.

A guidance-only skill that helps an agent write a real strategy and audit an existing strategy document, using a published framework that separates real strategy from goal lists and slogans. A real strategy has three parts: a diagnosis of the critical obstacle, a guiding policy that sets the approach, and a set of coordinated, funded actions. The skill gives the agent procedures to build these parts, tests that detect the four signs of bad strategy, a reproducible 0-10 score, guidance on where an organization gets strategic power, and guidance on how to use industry shifts and a competitor's resistance to change. The skill has no scripts and needs no network access.

## Purpose

Help the user turn goal lists, vision decks and initiative lists into a one-page strategy with a diagnosis, a guiding policy and coordinated actions. Help the user audit a strategy document, score it, and get a specific rewrite path.

## Triggers

- The user asks whether a company, product or team plan is a real strategy or only a set of goals.
- The user asks to audit or score a business strategy document or a strategy section of a board or investor deck against this framework.
- The user asks to write a strategy diagnosis, a guiding policy or a set of coordinated strategic actions for a company or product.
- The user names this framework, its three-part strategy core, or its four signs of bad strategy.
- The user asks how to find strategic leverage, a near-term achievable objective, or the weakest link that limits a business.

## Outputs

- A one-page strategy core: a one-paragraph diagnosis, a guiding policy with an explicit list of excluded options, 3 to 5 resourced actions, a stop-doing list and a review trigger.
- A strategy audit report: a 0-10 score, the real challenge as the agent sees it, findings for each sign of bad strategy with a quote from the document, what to keep, and numbered rewrite steps.
- A short brief about a market shift: facts that already changed, readings of the 5 signals, who is badly placed, the likely end state, the timing risk and the user's own advantage.
- Advice on sources of strategic power, inertia types and internal disorder, in plain language that is specific to the user's situation.

## Capabilities

- reads: Strategy documents, plans or deck text that the user supplies in the conversation or names as files.

## Behaviors

- b1. Given The user supplies a strategy, plan or strategy document to rate., when The agent scores it., then The agent checks the document against an 8-question checklist and counts the questions that pass. The 8 questions are: is the critical challenge named; does a guiding policy exclude whole classes of action; are the actions coordinated and funded; would this strategy be wrong for the nearest competitor; is the first objective close enough to reach; does the plan use a market shift, an asymmetry or a rival's inertia; is there an explicit list of things the organization will not do; has someone tried to break the strategy before adoption. The agent maps the pass count to a 0-10 score: 8 passes give 9-10, 6-7 give 7-8, 4-5 give 5-6, 2-3 give 3-4, 0-1 give 0-2. The agent reports the score and the specific changes needed to reach 10.
- b2. Given The agent scores a document., when The agent describes the score band., then The top band means all three core parts exist, the strategy aims at a point of high leverage and lists what it will not do. The next band means the core exists but one part is weak. The middle band means the challenge is named but the plan is a list of separate initiatives. The low band means mostly goals and vision with no diagnosis. The bottom band means buzzwords, long lists of objectives and denial of the real challenge.
- b3. Given The user wants to write a diagnosis., when The agent guides the diagnosis step., then The agent has the user list 15 to 30 raw problems without filtering, group them by shared cause into candidate challenges, rate each candidate on how much of the rest it would solve (unlock) and whether the organization can act on it with available resources (addressability), and choose one. A second challenge is allowed only when it clearly comes after the first in sequence. The agent writes the diagnosis as one falsifiable paragraph in plain language that names a cause or structure, not a symptom.
- b4. Given The agent forms a diagnosis., when The situation matches a known pattern., then The agent names the pattern and its implication. Patterns: one weak stage that limits the whole system; an industry-wide shift in costs or rules; internal disorder with overlapping products and drifting prices; head-on competition where the rival is strongest; effort spread too thin for any result to show.
- b5. Given A diagnosis exists., when The agent helps write the guiding policy., then The agent drafts 3 to 5 candidate policies, each stating the approach, where effort concentrates, and the asymmetry that makes it work for this organization. For each candidate the agent lists at least 3 significant options it excludes, and drops a candidate that excludes nothing. The agent checks that each candidate addresses the named obstacle, and the user picks exactly one.
- b6. Given A guiding policy exists., when The agent designs the actions., then The agent derives actions only from the policy and does not relabel an existing roadmap. The agent checks each pair of actions for whether one helps, hinders or does not affect the other, and resolves every hindering pair now. Each action gets an owner, people, budget, start date and a completion test. The agent writes a stop-doing list that frees the resources the actions need. The first action starts within 2 weeks. The set has 3 to 5 actions.
- b7. Given A draft strategy core exists., when The agent decides whether it is complete., then The agent requires all of: a falsifiable one-paragraph diagnosis a skeptic would accept; one policy with 3 or more excluded options and a named asymmetry; 3 to 5 reinforcing, resourced actions; a stop-doing list that funds the actions; a total length of one page that a person can explain in 5 minutes; and a date or metric that triggers a new test of the diagnosis. If any item fails, the agent calls it a draft.
- b8. Given The user supplies text from a strategy document., when The agent checks for empty buzzword language., then The agent restates each key sentence in plain words, negates it to see whether the opposite is absurd, counts common buzzwords per page and flags more than 2 per page in key sentences, flags terms that need other undefined terms to explain them, and asks what a person would do differently next week because of the sentence. A sentence that fails these tests is flagged as empty language.
- b9. Given The agent audits a document., when The agent checks whether the document faces its challenge., then The agent looks for a section that names the actual obstacle, explains why performance is what it is, names competitors and why they win, and contains at least one fact that is unflattering to the authors. A document with none of these is flagged as avoiding the challenge.
- b10. Given The agent audits a document., when The agent checks whether goals stand in for strategy., then The agent sorts the verbs of the strategy section into ambition verbs (grow, increase, achieve) and choice verbs (concentrate, exit, replace). A section with only ambition verbs is a goal list. For each numeric target the agent asks what change produces it and whether the number came from a diagnosis or from a wish. Motivational phrases used as the method are flagged.
- b11. Given The agent audits a document., when The agent checks the strategic objectives., then The agent flags a list of more than 5 priorities, a list the organization cannot staff, or a list where no item conflicts with another, as an unchosen wish list. The agent flags an objective that only restates the desired end state, such as becoming the market leader, as too distant to act on.
- b12. Given The user asks for a full audit of a strategy deck or plan., when The agent runs the audit., then The agent lists every section and classifies each as diagnosis, policy, action, goal, evidence, empty language or other. It looks for the diagnosis, tests the policy with the negation test and a competitor-swap test, tests actions for coherence, resourcing and link to the policy, applies the four sign checks with quotes, scores the document, and writes a rewrite path. The report leads with the diagnosis the agent believes the document avoided, and the rewrite path always starts with writing the diagnosis paragraph.
- b13. Given The agent explains why a document shows bad strategy., when The cause is relevant to the fix., then The agent names the likely cause: leaders who avoid a painful choice and fund everything a little, a fill-in template of vision, mission and values that never forces analysis, or a culture of positive thinking that treats a diagnosis as disloyal.
- b14. Given The user needs to choose where to apply strength., when The agent advises on sources of power., then The agent names which of 6 sources fits: leverage (anticipation of predictable behavior, a point where effort is amplified, and concentration past the threshold where results show); near-term objectives sized to ambiguity; a weakest-link system; a deliberate design of parts that fit together; focus on a narrow segment with several coordinated policies; and use of an existing advantage. The agent states that a strategy with no named source of power is effort without insight, and that real strategies usually combine 2 or 3 sources.
- b15. Given The team is stuck on a target that is too far away., when The agent helps set a near-term objective., then The agent sizes the objective to ambiguity: about 12 months for a stable known market, about one quarter for a known direction with unknown mechanics, and 2 to 6 weeks for a new market. The objective has one owner, a completion test an outsider can verify, and a deadline inside one planning period. When the team waits on an unknown fact, the agent recommends writing a dated assumption and building against it until evidence arrives.
- b16. Given Effort is high everywhere and results are low., when The agent checks for a weakest-link system., then The agent maps the stages, sets a good-enough level per stage from the best rival or user expectation, measures each stage against it, and confirms that gains in strong stages did not move the overall metric. The agent advises fixing weak stages one at a time and not judging progress by overall metrics until the last weak stage is fixed.
- b17. Given The organization holds an asymmetry over rivals., when The agent advises on how to use it., then The agent states that an advantage counts only where customers choose between rivals and must change cost or willingness to pay. The agent offers 4 moves: deepen it, extend it to nearby markets, grow demand where it decides the outcome, and strengthen barriers to copying such as network effects, brand, switching costs or know-how.
- b18. Given The user's industry is changing., when The agent assesses the shift., then The agent reads 5 signals: rising fixed costs that force consolidation, rule changes, predictable forecasting errors by the crowd, the defensive moves of incumbents, and the likely efficient end state of the industry. The agent produces a one-page shift brief. The brief always includes a timing-risk line, because shifts usually take longer than expected.
- b19. Given An incumbent, the user's own organization or a rival, resists change., when The agent diagnoses the resistance., then The agent classifies it as routine (old procedures keep running), culture (identity blocks change), or proxy (the incumbent profits from its customers' reluctance to switch). For each type the agent gives a fix for the incumbent and an attack for a challenger, such as making customer switching easy and visible against proxy resistance.
- b20. Given Product lines, prices or ownership have drifted., when The agent runs a disorder check., then The agent plots offerings by price against need, traces margin per offering to find unchosen cross-subsidies, lists recent discounts and exceptions, and redraws a clean structure with one owner per line. If the problem would remain with zero competitors, the agent calls it internal disorder and recommends cleanup, not repositioning.
- b21. Given The user is a challenger facing an incumbent., when The agent suggests a plan of attack., then The agent offers 3 options with their risks: price so that following would destroy the incumbent's protected revenue line, provided the challenger's lower cost is structural and not subsidized; commit fully to a market shift with a designed configuration and a ladder of near-term objectives, sized to survive late arrival; or attack customer switching reluctance with migration tools, aimed at moments such as renewals.
- b22. Given The user is about to commit to a strategy., when The agent tests it., then The agent treats the strategy as a hypothesis. The agent generates real alternatives, attacks the leading option as hard as a rival's plan, simulates critiques from 2 or 3 named expert viewpoints chosen for the situation, asks what else could explain the facts, and keeps the strategy core and the not-doing list in writing.
- b23. Given The skill describes further reading., when The agent recommends books., then The agent names titles and authors only, with no links that carry referral or tracking parameters.

## Errors

- If the user supplies no document or situation details, the agent asks for the plan text or a short description of the business, its numbers and its main problems before it scores or drafts.
- If the user lists goals only, the agent does not score them as a strategy. It explains that goals state an ambition and asks for or proposes a diagnosis.
- If the user asks for two guiding policies, the agent states that two policies mean no choice was made and asks the user to pick one.
- If a proposed policy excludes nothing, the agent flags it as a platitude and asks what it rules out.
- If an action has no owner or no resources, the agent flags it as a hope and asks for an owner, budget and date.

## Invariants

- Every score comes from the 8-question pass count, so the same document gets the same score on each run.
- A strategy core always has exactly one diagnosis and exactly one guiding policy.
- A diagnosis names an obstacle that includes internal causes when the evidence shows them. The agent does not soften it to protect people.
- Every audit report includes a proposed diagnosis and a rewrite path, not only criticism.
- Advice on barriers to copying rests on value delivered to customers, not on lock-in made only to trap users.
- Advice on market shifts serves a new need better and never creates fear about the old option.
- The simulated expert panel is used to find flaws, not to approve a decision already made.
- The skill text contains no affiliate, referral or tracking links.
- The skill text does not point the agent to other skills that the installed bundle does not contain.
- The skill is text guidance only. It runs no programs and makes no network calls.

## Test scenarios

- t1. Score a plan that is only goals. Expected: The agent counts at most 1 passing question, scores 0-2, flags goals as strategy and a distant end-state objective, and lists the changes needed, starting with a diagnosis.
- t2. Detect empty language with the negation test. Expected: The agent restates the sentence in plain words, shows that its negation is absurd, counts at least 3 buzzwords, and flags it as empty language with a proposed concrete replacement.
- t3. Flag a long priority list. Expected: The agent flags the list as an unchosen wish list because it has more than 5 priorities and no conflicts, and recommends 1 to 3 near-term objectives with the rest parked.
- t4. Draft a strategy core for a small company. Expected: The agent produces one diagnosis paragraph, one guiding policy with at least 3 excluded options, 3 to 5 actions each with owner, resources, start and completion test, a stop-doing list, and a review trigger, all on one page.
- t5. Reject two guiding policies. Expected: The agent states that two policies mean no choice was made and asks the user to pick one, showing what each would exclude.
- t6. Identify a weakest-link system. Expected: The agent diagnoses a weakest-link system at the setup stage, advises fixing that stage before more acquisition spend, and warns that overall metrics will lag the fix.
- t7. Classify incumbent inertia. Expected: The agent classifies this as proxy inertia and suggests a challenger attack that makes comparison and switching easy, timed to renewal dates.
- t8. Produce a market shift brief. Expected: The agent produces a one-page brief with facts already changed, the 5 signal readings, who is badly placed, the likely end state, a mandatory timing-risk line and the user's asymmetry.
- t9. Set a near-term objective under high ambiguity. Expected: The agent replaces it with an objective of 2 to 6 weeks, with one owner, an outsider-verifiable completion test and a deadline.
- t10. Recommend reading without tracking links. Expected: The agent lists titles and authors with no URLs that contain referral or tracking parameters.
- t11. Narrow trigger: unrelated planning task. Expected: The skill does not load.

## Open questions

- The mitigation plan has no SUP or OPQ entries for this skill, so replace_or_remove is empty. The 3 rewrite findings for this skill (affiliate links, broad triggers, pointers to absent skills) are covered by behavior b23, the triggers list and the invariants.
- The source keeps detailed guidance in several separate reference documents that the main document points to. The writer must decide whether to keep that split or merge the guidance; the behavior does not depend on it.
- The source includes worked examples and case studies. The writer must create new examples and must not reuse the source examples.
