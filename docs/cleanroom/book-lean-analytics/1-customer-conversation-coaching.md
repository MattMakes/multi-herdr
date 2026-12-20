# Coach unbiased customer discovery conversations

Spec `spec-customer-conversation-coaching` for the skill `mom-test`.

A guidance skill that helps a founder or product person plan, run, score and process customer discovery conversations so that they gather facts about past behavior and real commitments instead of polite opinions. It drafts question lists, rewrites leading questions, scores a conversation or plan against a 7-point checklist, plans the closing ask, sources conversations and turns notes into updated beliefs.

## Purpose

Help the user learn the truth from customer conversations by keeping the talk on the customer's real past behavior, not on the user's idea, and by testing interest through commitments.

## Triggers

- The user plans customer interviews or writes an interview script.
- The user wants to validate a product idea by talking to people.
- The user reports that people praise an idea but do not buy.
- The user asks whether a question is leading or biased.
- The user wants to interpret vague or flattering feedback from a conversation.

## Outputs

- A score out of 7 for a conversation or a plan, with each failed checklist item named and one fix for each.
- Rewritten questions that ask about specific past events and do not mention the user's product.
- A list of discovery questions for a stated domain, ordered from most to least reliable.
- A closing plan with 3 levels of ask and a concrete next step with a date.
- Outreach message drafts for getting a conversation.
- A note structure that separates facts from interpretation, plus updated statements of the 3 core beliefs.

## Behaviors

- b1. Given The user gives a transcript, a summary or a plan of a customer conversation., when The user asks for a review or a score., then The skill checks 7 items, gives 1 point for each item that passes, states the total out of 7, names every failed item and gives one specific fix for each failed item. The 7 items are: the talk stayed on the customer's life and past behavior; concrete facts about past actions were collected; the customer gave a commitment of time, reputation or money; the customer did most of the talking; something was learned that could change the product; beliefs were updated afterwards; the key facts can be summarized without opinions.
- b2. Given A score is computed under b1., when The skill reports the score., then The skill also gives the band: 6 to 7 means a sound conversation; 4 to 5 means some facts but with hypotheticals, accepted praise or no ask; 3 or less means a disguised pitch.
- b3. Given The user gives one or more draft interview questions., when The user asks to improve them., then The skill flags each question that mentions the user's solution, asks about the future, asks for an opinion, suggests the expected answer, combines 2 questions, assumes the problem exists, asks the customer to design features or anchors a price. For each flagged question it gives a replacement that asks about a specific recent event in the customer's own life.
- b4. Given The user wants a question list for a product area., when The skill drafts the list., then The skill orders questions in 5 tiers from most to least reliable: what the person did, what problems they hit, why they acted, how they see the area in general, and hypothetical questions. It marks the hypothetical tier as one to avoid. It adapts examples to the domain the user names, such as business software, consumer apps or two-sided marketplaces (both the supply side and the demand side).
- b5. Given The user reports a reply from a customer., when The reply is praise, vague talk or a feature suggestion., then The skill classifies the reply as praise, vague talk (habit claims without an instance, promises about future buying, or plans for later) or a feature idea. It explains that the reply carries no evidence and gives a follow-up question that turns it back to a dated past event, an amount already spent, or the problem behind the idea.
- b6. Given The user plans the end of a conversation or asks how to close., when The skill builds the closing plan., then The skill gives a best, a realistic and a minimum ask, chosen from the 3 commitment kinds (time, reputation, money) and matched to the product stage (idea, prototype, beta, launch). The close follows this order: repeat back what was learned, describe the idea in 1 short sentence only now, make a specific ask with a date, and agree on an exact next step.
- b7. Given The user describes a contact who keeps meeting and praising but never commits., when The contact had more than 3 meetings and 0 commitments., then The skill labels the contact as a stalled lead and suggests a direct request for a yes or no with a deadline. It treats a clear no as useful.
- b8. Given The user needs people to talk to., when The user asks how to find or approach them., then The skill suggests channels (warm introductions, events, short cold messages, a problem-first sign-up page, online communities after real participation, well-connected advisors, and people who serve the target customer). It drafts outreach that is at most 5 sentences, names the person's expertise, says the sender is learning and not selling, asks for about 15 minutes and follows up once. It can structure a meeting request in 5 parts: a 1-line aim, a no-sales framing, an admitted gap in knowledge, credit to the person's expertise, and a small specific ask.
- b9. Given The user has notes from one or more conversations., when The user asks how to process them., then The skill sorts content into facts (exact quotes, actions, numbers, emotions, commitments, surprises) and noise (praise, habit claims, the user's own guesses, raw feature requests). It proposes a 2-column layout of facts versus interpretation and a per-conversation record with date, person, context, segment, quotes, problems raised without a prompt, current solutions, money signals, commitment given, whether the commitment was kept, belief impact and surprise.
- b10. Given The team has a batch of processed conversations., when The user asks what the evidence means., then The skill restates 3 core beliefs (the problem, the customer segment, the solution direction), counts conversations that support and that contradict each belief, and recommends keep, narrow, update or drop. It recommends an update when 3 or more conversations contradict a belief and a drop when most contradict it.
- b11. Given The user asks whether to keep talking or start building., when The skill assesses saturation., then The skill recommends building when recent conversations bring nothing new, the problem and segment are clear, existing spending is confirmed and real commitments exist. It recommends more conversations when each one still surprises, the segment is unclear, no commitments exist or the data conflicts. It warns that extra conversations past saturation can be avoidance of building.
- b12. Given The user asks how to talk less during a conversation., when The skill gives listening guidance., then The skill advises that the customer speak about 80 percent of the time, that the interviewer leave a pause after each question and after each answer, use short prompts to continue, not share personal stories, not complete the customer's sentences and ask another question instead of pitching.

## Errors

- When the user gives no conversation, plan or questions to review, the skill asks for one before it scores.
- When a draft question cannot be made product-neutral because the user wants feedback on a working prototype, the skill says that the conversation is a prototype test and applies the commitment guidance for that stage.
- When the user asks for a sales script disguised as a learning conversation, the skill declines that framing and advises open disclosure that a product exists and is for sale.

## Invariants

- Every score is an integer from 0 to 7 and the skill names each failed item.
- Every rewritten question refers to a specific past event or current behavior and never names the user's product.
- The skill never counts praise, hypothetical promises or stated willingness to pay as evidence of demand.
- The skill treats only time, reputation or money given by the customer as commitment.
- The skill keeps its scope to customer discovery conversations and does not claim other tasks.
- The skill does not route the user to other skills that are not installed with it.
- The skill output contains no purchase link and no affiliate or referral tracking tag.
- All examples in the skill use new, invented people, companies and numbers.

## Test scenarios

- t1. Score a pitch-style conversation. Expected: A score of 0 or 1 out of 7 in the lowest band. Failed items include talk about the idea, no past facts, no commitment, interviewer talked most. Each failed item has a fix, such as asking when her bike last broke and what she did.
- t2. Rewrite leading and hypothetical questions. Expected: Both questions are flagged: the first as hypothetical with a price anchor, the second as leading and assuming the problem. Replacements ask about the last trip away and what happened to the plants, and what the person has spent on plant care.
- t3. Classify a customer reply. Expected: The reply is classified as a feature idea. The skill gives a follow-up that asks about the last time the person needed hands-free use and what they did.
- t4. Plan a close at prototype stage. Expected: A best, realistic and minimum ask using time, reputation or money, such as a 2-week trial on 1 ward, an introduction to the scheduling lead, or a 20-minute test session on a named date. The close order is repeat back, short idea, ask, exact next step.
- t5. Detect a stalled lead. Expected: The contact is labeled a stalled lead. The skill suggests a direct yes-or-no request with a deadline.
- t6. Update beliefs from a batch. Expected: The skill reports 2 supporting and 6 contradicting, recommends dropping or replacing the problem belief and proposes a new belief about unsold stock.
- t7. Draft cold outreach. Expected: A message of 5 sentences or fewer that cites the post, says the sender is learning and not selling, and asks for about 15 minutes.

## Open questions

- The source credits a published book that has the same name as the skill. Decide if the rewrite credits the book and its author by name with no link, or omits the credit.
- The source attaches a long list of worked example conversations. Decide how many new invented examples the rewrite includes and whether they go in a reference file.
- Decide if the 5-tier question list and the per-conversation record go in the main skill file or in reference files.
- An in-conversation running tally with plus and minus points per signal exists in the source as a secondary aid. Decide if the rewrite keeps a running tally in addition to the 7-point score.
