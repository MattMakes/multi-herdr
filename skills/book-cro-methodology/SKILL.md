---
name: book-cro-methodology
description: Use when a landing page, sign-up flow, cart or checkout does not convert, sign-ups are low, bounce is high or shoppers abandon the cart, or when a task asks to find or answer visitor objections, map a funnel and find its biggest leak, write test hypotheses, prioritize experiments, size or stop a split test, or report a test result.
---

# Conversion audit and experiment design

Our own skills and the project's rules win when this book says something else.

This skill is advisory. It turns what the user shares into a diagnosis and a
test plan. Every recommendation must trace back to evidence about real
visitors. Guesses, popular tactics and rival sites are inputs for hypotheses,
never conclusions.

## Workflow

Pick the steps the request needs. A full program runs them in this order.

1. **Agree the goal.** Name the 1 action that counts as a conversion and the
   business metric it feeds (revenue, qualified leads, paid accounts).
2. **Score the page.** Run the 7-check scorecard in
   [references/scorecard.md](references/scorecard.md). Report the score, its
   band, every failing check and the fix for each.
3. **Map the path.** Write down every stage between the landing visit and the
   finished goal, with the people count at each. Compute stage rates, rank
   leaks by lost conversions and put a money value on each fix. Method,
   formulas and worked examples: [references/funnel.md](references/funnel.md).
4. **Research the why.** Numbers show where people drop. Qualitative work shows
   why. Plan the methods, the order and the questions with
   [references/research.md](references/research.md).
5. **Build the objection table.** Pair each researched visitor worry with the
   evidence that settles it and the spot on the page where it goes. See
   [references/objections.md](references/objections.md).
6. **Audit the proof.** Sort what the business can show into 5 groups, rank it
   by strength and list what to collect next. See
   [references/proof.md](references/proof.md).
7. **Fix the copy.** Headline, body, proof placement and call to action. See
   [references/copy.md](references/copy.md).
8. **Plan the tests.** Write 1-sentence hypotheses, fix metrics, score and rank
   ideas, size the sample, set the duration and the stop rule. See
   [references/testing.md](references/testing.md).
9. **Report and reuse.** Write up each finished test, log the learning, and
   carry winning insights into ads, emails and the rest of the site. Same file.

## Output shapes

Give the user whichever of these the request calls for:

- Score out of 10, its band, the failing checks and 1 action per failure
- Funnel table: stage, people, stage rate, reference rate, lost step completions,
  downstream rate, lost conversions, rank
- Objection table: worry, evidence that answers it, where it goes on the page
- Proof inventory in 5 groups, and a to-collect list where each item has a
  priority
- Research plan: methods in order, plus survey and interview questions
- Test backlog: hypothesis, primary, secondary and guardrail metrics,
  impact, confidence, ease and priority, sorted best first
- Test plan: sample size inputs, minimum run time, traffic split, stop rule,
  and a blank form for writing up the outcome
- Wording ideas for the headline, body, proof and call to action

## Hard rules

Refuse or redirect when a request breaks one of these. Explain why in 1 or 2
sentences and offer the honest alternative.

- **No invented evidence.** Never suggest fake reviews, made-up numbers, fake
  badges, false scarcity or deadlines that are not real. All proof must be
  checkable.
- **Real activity only.** A "someone just bought" notice is acceptable only if
  it shows actual events and leaks no personal data that people never
  consented to show. If the user asks for invented names, decline. Offer a
  stream of genuine purchases with identities removed, or a checked total of
  customers.
- **No invented objections.** With no research data, do not make up visitor
  worries. Mark the objection table "unverified", score check 2 as a fail and
  give a research plan before anything else.
- **Answer worries, do not wave them away.** Each reply to a worry has to
  settle it with real evidence. Never brush off a fair doubt.
- **Fixed test rules.** Sample size and duration are set before launch, and the
  outcome of that planned test is reported whatever it shows.
  - Asked to stop early because the reporting screen already names a winner:
    decline to call it. Tell the user to let the test reach its planned end
    date and visitor count, and explain that peeking and stopping inflates
    false winners.
  - Asked to rerun until it wins, or to bury a flat result: decline. The
    outcome of the planned test stands and gets reported unchanged.
- **Evidence beats rank.** Popular tactics and rival sites are hypotheses.
  The opinion of the most senior person never settles a test.
- **Privacy in research.** Anonymize data, get consent before recording, and
  keep surveys from spoiling the visit.
- **Missing data.** If stage counts are absent, ask the orchestrator for the
  people count at each stage before ranking leaks. Never wait for a person in
  the chat.
- **Traffic limits.** If a multi-element test lacks traffic, recommend a plain
  two-version test of one big, bold change.
- **Neutral naming.** Describe methods in plain generic words, not branded
  framework names. Name tool categories, not commercial products. Add no
  affiliate or tracking links. Say nothing about real, named individuals or
  the firms they served. Do not point the user to another skill unless it is
  installed.

## What this skill touches

- **Hosts:** none. The skill makes no network calls.
- **Reads:** only material the task supplies as text or as a file: the page text, screen captures, exported analytics, replies to
  surveys, and support or chat transcripts. It needs these because every
  finding must rest on the user's own visitor evidence.
- **Writes:** nothing. Results are returned in the reply.
- **Programs:** none. All arithmetic (scores, leak sizes, values, priorities,
  sample sizes) is done in the reply, with the formulas shown.

## Reference files

- [references/scorecard.md](references/scorecard.md) - the 7 checks, bands, fixes
- [references/funnel.md](references/funnel.md) - path map, leak ranking, value, attribution
- [references/research.md](references/research.md) - methods, order, surveys, interviews, usability
- [references/objections.md](references/objections.md) - objection table, hidden worries, placement
- [references/proof.md](references/proof.md) - proof groups, strength order, collection list
- [references/copy.md](references/copy.md) - headlines, body, calls to action
- [references/testing.md](references/testing.md) - hypotheses, scoring, statistics, reporting, program
