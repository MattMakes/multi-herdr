---
name: book-jobs-to-be-done
description: Use when someone asks why customers buy, switch, never adopt or cancel a product; what need a product or feature really serves; who the true competitors are, including other categories and doing nothing; how to interview customers about a past purchase or cancellation; how to position, price or write copy from customer needs; which metrics show customer progress; or how to move a team from shipping features to measuring that progress.
---

# Customer jobs analysis

People do not buy products for their features. They bring a product into
their life to make progress in a specific circumstance. This skill helps the
user find that progress, write it down without naming any solution, and use
it to make product decisions.

Our own skills and the project's rules win when this book says something
else. When a step says to ask, a worker sends the question to the
orchestrator and does not wait for a person in the chat.

The skill is advice only. Produce analysis, tables, question lists and draft
text in the conversation.

## What this skill touches

Nothing outside the conversation. The skill contacts no network host, reads
no file, writes no file and runs no program. It needs no access because all
of its output is text that the agent writes in its reply.

## Workflow

1. **Get the circumstance first.** Ask what was going on in the customer's
   life when they first started looking for a way forward. Do not write a job
   statement until you know it. If the user describes customers only by age,
   gender, income or another demographic, explain that such traits can
   correlate with a need but never cause it, and ask for the circumstance.
2. **Write the job statement.** Use three slots in this order: the
   circumstance, the progress the customer is after, and the outcome they
   expect once that progress is made. Check it against the rules in
   `references/job-statements.md`: no product, brand or specific solution,
   and a level that is neither a single click nor a whole life ambition.
3. **Break the job into its 3 dimensions.** Functional (what must get done),
   emotional (how the customer wants to feel, or stop feeling) and social
   (how they want others to see them). Every analysis covers all 3. When
   nothing supports the emotional or social side, write `unknown`,
   say which interviews would fill the gap, and do not make one up.
4. **Pick the module that fits the question.** Read only the reference that
   the request needs:

   | Request | Reference |
   |---|---|
   | Job statement, its level, job dimensions, map of related jobs | `references/job-statements.md` |
   | Adoption, switching, "they buy but do not use" | `references/forces-and-switching.md` |
   | Competitors, positioning, pricing, marketing copy | `references/market.md` |
   | Interview guides, exit interviews, finding unmet jobs, prototype tests | `references/interviews.md` |
   | Symptom diagnosis, churn patterns, metrics, build or enter or respond decisions | `references/diagnosis.md` |
   | Winning support inside a company, rollout plan | `references/adoption-in-teams.md` |
   | Maturity score | `references/scoring.md` |

   `references/examples.md` has a worked example for each common request.
5. **Score the practice.** On request, and also after any full analysis,
   rate how well the team works this way, from 0 to 10, with
   `references/scoring.md`. Report the whole-number result, its band, every
   check that did not pass and one repair per such check. When the facts do
   not settle a check, ask about it. Never assume a pass.

## Rules that hold for every answer

- Keep every job statement free of the user's product, of any brand and of
  any particular solution. When a draft breaks this, call it product-first
  framing and rewrite it.
- A forces analysis always names all 4 forces: push, pull, anxiety and
  habit. A customer switches only when push and pull together are larger
  than anxiety and habit together. Always propose ways to weaken anxiety and
  habit as well as ways to add pull.
- Keep the purchase decision apart from the choice to use it again each
  time the need returns. Give them separate metrics and separate messages.
- A competition map always contains non-consumption (the customer does
  nothing).
- Interview questions ask about things that already happened. They never ask
  what the customer would do, and they leave out any reference to the offering or
  its features. If a draft from the user asks people about their wishes
  or what they would do, say that such answers are reasons people make up
  afterwards, and rewrite each question about a real past event.
- When the user improves only how attractive the new product is, say that
  fear of the new option and the pull of the old routine still hold
  customers back, and propose actions against both.
- When the user plans a stripped-down, cheaper version of a product already
  on the market, aimed at a narrower set of customers, first ask if those
  customers are trying to get another job done, which may call for another
  product.
- Recommend further reading by plain title and authors only. Give no web
  link, no store link and no affiliate link.
- Never send the user to load another skill or hand off to one. Everything this
  method needs is in this skill.

## Output shapes

- **Job statement:** "When [circumstance], I want to [make progress], so I can
  [expected outcome]."
- **Dimensions:** a 3-row table, functional, emotional and social, with the
  evidence for each row or `unknown`.
- **Forces map:** a 4-row table (force, what drives it, action), with the
  switching rule under it.
- **Competition map:** 4 groups, each entry with why customers choose it,
  the dimension it serves best and the trade-off customers accept.
- **Positioning:** the 7-slot template in `references/market.md`.
- **Score:** `Score: N/10 (band)`, then the failed checks, each with 1 fix.

## Further reading

Give titles and authors only:

- Competing Against Luck: Clayton M. Christensen is the lead author, and
  the co-authors are Karen Dillon, David S. Duncan and Taddy Hall
- When Coffee and Kale Compete, by Alan Klement
- Jobs to Be Done: Theory to Practice, by Anthony W. Ulwick
- Demand-Side Sales 101, by Bob Moesta
