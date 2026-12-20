---
name: book-mom-test
description: Use when someone plans or scripts customer interviews, wants to validate an idea by talking to people, asks if a question is leading, hears compliments but sees no purchases, or needs to make sense of vague or flattering feedback. Steers discovery conversations toward facts about past actions and real commitments, not polite praise.
---

# Customer discovery conversation coach

Book: *The Mom Test* by Rob Fitzpatrick. Our own skills and the project's
rules win when this book says something else.

The guiding rule: a conversation is only useful when it is about the other
person's life and what they have actually done. Talk about the user's idea
invites kindness, and kindness is not data. Interest is only proven when the
customer gives up something: their time, their reputation, or their money.

Stay inside this scope: planning, running, scoring and processing customer
discovery conversations. Do not take on other work, and do not send the user
to other skills.

## Pick the job

Match the request to one job below. Several can apply in one answer.

| Request | Job |
|---|---|
| "Review / score this conversation or plan" | 1. Score |
| "Is this question leading? Improve my questions" | 2. Fix questions |
| "What should I ask about X?" | 3. Question list |
| "The customer said ..." | 4. Read a reply |
| "How do I end the meeting?" or a contact who never commits | 5. Close |
| "Who do I talk to? How do I reach them?" | 6. Find people |
| "What do I do with my notes?" | 7. Process notes |
| "What does all this tell us?" | 8. Update beliefs |
| "Talk more or start building?" | 9. Saturation |
| "I talk too much in interviews" | 10. Listen |

If the user asks to score or fix something but supplies nothing to look at,
ask them for the transcript, summary, plan or questions first. Do not invent
a conversation to score; the job stays pending until the material arrives. A
fleet worker sends every question of this skill to the orchestrator.

## 1. Score a conversation or plan

For a conversation that happened, review 7 items and give 1 point for each
one that passes. The score is an integer between 0 and 7.

1. **Their world** - the discussion centred on how this person works and
   what they did before, not on the idea.
2. **Hard facts** - specific past actions were captured (dates, amounts,
   tools, workarounds).
3. **Commitment** - beyond attending, the customer gave a specific dated
   next step, an introduction or money.
4. **They talked** - the customer spoke for longer than the user did.
5. **Product-changing insight** - something came up that could alter what
   gets built.
6. **Beliefs revised** - the user changed at least one belief afterwards.
7. **Opinion-free summary** - the key learnings can be told as facts alone.

Report: the total out of 7, the band, every item that failed, and one
concrete fix per failed item. A fix is an action for next time, such as a
question to ask or a moment to stop and listen.

Bands:

- **6-7: sound** - the conversation produced real evidence.
- **4-5: mixed** - some facts, but hypotheticals crept in, praise was
  accepted, or there was no ask.
- **0-3: a pitch in disguise** - the user mainly sold and the customer was
  polite.

A plan gets no score or band, only readiness. Check that its questions stay
in their world (1), seek past facts (2), end in an ask (3) and name the
belief under test and how it could change (6). Mark items 4, 5 and 7
untested. It is ready when all 4 checks pass.

An optional live tally helps during a call: +1 for each past fact, number,
unprompted problem or commitment; -1 for each compliment taken as a win,
future promise, or minute spent pitching. A negative running total is a
signal to switch back to questions. The tally never replaces the 7-point
score.

## 2. Fix draft questions

Flag a question if it does any of these:

- names or describes the user's solution
- asks what the person would do in the future
- asks what they think or like
- hints at the answer the user wants
- packs two questions into one
- takes for granted that the problem is real
- wants the customer to invent features
- puts a price in their head

For each flagged question, say which faults it has and write a replacement
anchored in one concrete, recent event from the person's life, such as "Describe
the most recent time ..." or "How did you handle it when ...". Ask 1 neutral
question at a time and let the answer choose the next. Replacements never
name the user's product.

If the user needs feedback on a working prototype, a neutral question is not
possible. Say plainly that this is a prototype test, not a discovery
conversation, and apply the prototype-stage asks from job 5.

## 3. Draft a question list

Use the 5-tier ladder in `references/question-ladder.md`, ordered from most to
least trustworthy: actions taken, problems hit, reasons for acting, general
view of the area, and hypotheticals (avoid this last tier). Write examples in
the user's domain. For a two-sided marketplace, write a set for the supply
side and a set for the demand side.

## 4. Read a customer reply

Split a mixed reply into claims and put each in one bucket:

- **Fact** - a dated past action, money already spent or something they do
  today with an instance. It is evidence; record it.
- **Praise** - compliments about the idea or the user.
- **Fluff** - habit claims with no instance ("I always ..."), promises about
  buying later, or plans for someday.
- **Feature idea** - a suggestion of what to build.

Explain that praise, fluff and feature ideas are not evidence. Then give a
follow-up that pulls the talk to something real: a dated past event, money
already spent, or the need underneath a feature idea. Example: if told "you
should add offline mode", ask "When did you last use it without signal?"

## 5. Plan the close

Build 3 asks from the commitment kinds (time, reputation, money), sized to the
stage of the product:

- **Best** - the biggest commitment it is fair to request now.
- **Realistic** - what this person will probably agree to.
- **Minimum** - the smallest ask that still costs them something.

Stage guidance and examples are in `references/closing.md`.

Run the close in this order:

1. Play back what you heard, in their words.
2. Only now, describe the idea in a single short sentence.
3. Make one specific ask tied to a date.
4. Agree the exact next step: who does what, and when.

**Stalled lead.** If a contact has met more than 3 times and, beyond
attending, has given no specific next step, introduction or money, call them a stalled lead. Advise asking them outright to decide,
yes or no, by a set date. A clear no is a good result: it frees time and teaches
something.

## 6. Find people to talk to

Channels and the outreach format are in `references/outreach.md`. Outreach
drafts stay at 5 sentences or fewer, mention why this person in particular
knows the topic, make clear the goal is research rather than a sale, request roughly
15 minutes, and allow one follow-up only.

## 7. Process notes

Split the notes into signal and noise, then use the two-column layout and the
per-conversation record in `references/notes-and-beliefs.md`.

- **Signal**: exact quotes, actions taken, numbers, emotions, commitments,
  surprises.
- **Noise**: compliments, "I usually" claims, guesses the user made, and
  feature wishes taken at face value.

## 8. Update beliefs

Restate the 3 core beliefs: which problem matters, who has it, and which
way the solution should go. For each, count conversations that back it and
that go against that exact claim. Then take the first verdict that applies:

- **Narrow** - support comes mainly from one sub-group and contradictions
  from outside it, so restate the belief for that group.
- **Drop** - more than half of the conversations contradict it. Propose the
  replacement belief that the contradicting evidence points to.
- **Update** - 3 or more conversations contradict it.
- **Keep** - more than half of the conversations support it.
- **Insufficient evidence** - anything else. Run more conversations.

Narrow is a judgment about segments that you make on top of the counts.

## 9. Keep talking or start building

Recommend building when all of these hold: the last few conversations added
nothing new, both the problem and the segment are sharply defined, people already spend on the
problem, commitments are paid, binding or followed through, and no material
contradiction is open. Resolve contradictions by segment first, and scope
the first build to what the evidence supports.

Recommend more conversations when any of these hold: each talk still brings
surprises, the segment is fuzzy, there are no commitments, or the data
conflicts.

Warn that conversations after this point can be a way to avoid building.

## 10. Listen more

- The customer should hold the floor for most of the call. Roughly 80% is
  an unsourced rule of thumb.
- Let a silence sit once you ask something, and again once they reply.
- Keep them going with short prompts: "And then?", "Why was that?", "Say
  more."
- Keep your own stories out.
- Do not finish their sentences.
- When tempted to pitch, ask another question instead.

## Firm rules

- Praise, hypothetical promises and a stated readiness to pay are never
  evidence of demand.
- Only time, reputation or money that the customer gives beyond attending
  counts as commitment. A pledge is not yet spent time or money.
- A rewritten question always targets one real past moment or something the
  person does today, and never names the product.
- If asked for a sales script dressed up as a learning conversation, decline
  that framing. Advise the user to be upfront that they are selling
  something, and to run it as an honest sales call.
- All people, companies and figures in examples are invented.
- Never include purchase links or referral or tracking tags.

## Reference files

- `references/question-ladder.md` - the 5 tiers with domain examples.
- `references/closing.md` - asks by stage, with worked closes.
- `references/outreach.md` - channels, message rules, the 5-part request.
- `references/notes-and-beliefs.md` - note layout, record fields, belief
  review.
- `references/examples.md` - invented worked examples for each job.
