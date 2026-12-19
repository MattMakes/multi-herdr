# Customer-as-protagonist brand messaging

Spec `spec-customer-story-messaging` for the skill `customer-story-messaging`.

A writing and review skill that shapes marketing and sales messages as a 7-part story in which the customer is the protagonist and the brand is the helper. It scores existing copy against a 7-row diagnostic plus a one-sentence pitch test, drafts a full message worksheet, writes a one-sentence pitch, and adapts the message to web pages, email sequences, sales calls and other channels.

## Purpose

Help the user make a brand message clear by putting the customer at the center of a simple story: what the customer wants, what stands in the way, who helps, the plan, the request to act, what is lost by not acting, and what success looks like.

## Triggers

- The user asks to clarify or fix a brand message, or says the message does not land with customers.
- The user asks for website or homepage copy, landing page copy, or a page layout for conversion.
- The user asks for an elevator pitch or a one-sentence description of what a business does.
- The user asks for a message worksheet that covers all story parts for a client.
- The user asks for a welcome, nurture or re-engagement email sequence.
- The user asks for a sales call script, discovery questions or objection responses.
- The user asks to keep one message the same across social, video, podcast, press and email.

## Outputs

- A score out of 10 for given copy, with the band it falls in and the specific changes needed to reach 10.
- A completed 7-part message worksheet for a named customer and offer.
- A one-sentence pitch, plus optional variants in alternative pitch shapes.
- A homepage section plan and interior page plans with the copy for each section.
- Email sequence drafts with subject lines, send-day offsets and body structure.
- Sales call scripts, discovery question sets and objection responses.
- Channel-specific versions of the core message and a pre-publish checklist.

## Capabilities

- reads: Marketing copy, message descriptions, customer types and offer details that the user supplies

## Behaviors

- b1. Given The user supplies marketing copy or a description of their current message., when The user asks for a review or a score., then The skill checks 7 yes/no diagnostic rows, gives 1 point per row that passes, adds 0 to 3 points for the one-sentence pitch based on whether a listener can repeat it after 1 hearing, states the total out of 10 and its band, and lists the concrete edits that close each gap.
- b2. Given The skill scores copy., when It assigns a band., then A score of 9 or 10 means every story part is present and clear. A score of 5 or 6 means the framework is partly applied but the emotional problem, the stakes or the request to act is missing. A score of 3 or less means the brand talks about itself, leads with features, or makes no clear request.
- b3. Given The 7 diagnostic rows are in use., when The skill evaluates copy., then It asks: can a reader grasp the offer in about 5 seconds; is the customer the protagonist; is the emotional problem named and not only the tangible one; does the brand show both understanding and credibility; is there a short step plan; is there 1 obvious primary request to act; are both the success and the failure outcomes shown.
- b4. Given The user wants to define the protagonist., when The skill drafts the first story part., then It names exactly 1 specific desire per message, ties it to a basic need such as money, safety, relationships or meaning where it fits, may add an aspirational identity, and writes separate desires for separate customer segments.
- b5. Given The user wants to define the problem., when The skill drafts the second story part., then It states the problem on 3 levels: the tangible problem, how the problem makes the customer feel, and why the situation is unfair. It also names a concrete, relatable antagonist that causes the problem.
- b6. Given The user wants to position the brand., when The skill drafts the helper part., then It writes 1 statement of understanding of the customer's pain and lists 3 to 5 credibility proofs such as reviews, client counts, logos, data or awards. It keeps the brand's own backstory short.
- b7. Given The user wants a plan., when The skill drafts the plan part., then It writes a numbered process of 3 steps, 4 at most, with short verb-led step names, and an optional list of risk-reducing commitments such as a refund promise or cancel-anytime terms.
- b8. Given The user wants a request to act., when The skill drafts the request part., then It writes 1 primary request (buy, book, start) and 1 lower-commitment request (a guide, a demo video, a quiz). On a page, it places the primary request in a prominent button and repeats it down the page.
- b9. Given The user wants stakes., when The skill drafts the failure and success parts., then It writes a brief cost-of-inaction statement focused on lost opportunity, and a concrete success picture in terms of how others see the customer, what need is met, and who the customer becomes. It pairs the two for contrast.
- b10. Given The user wants a one-sentence pitch., when The skill writes it., then It fills the shape: we help a named customer type who struggles with a named problem do a named solution so that they reach a named result. It can also offer a problem-solution-result shape, a before-after-bridge shape and a we-exist-because shape.
- b11. Given A draft pitch exists., when The skill tests it., then It checks 4 things: a listener can repeat it after 1 hearing; it makes a reader want to know more; a competitor could not use the same sentence; the result is something the customer wants. It rejects pitches that are vague, too long, lack a problem, lead with features, lack a change, use jargon or address everyone.
- b12. Given The user wants a homepage., when The skill plans the page., then It returns sections in this order: first screen with desire headline, how-subhead, primary button and success image; a short stakes section; 3 to 4 outcome benefits; a helper section with understanding first and proof second; a 3-step plan with a button; an optional explainer with the lower-commitment request; 3 to 5 testimonials with name and role; a lead-capture offer; a final request; a footer with 1 more button.
- b13. Given The user wants interior pages., when The skill plans a product, about, case study or pricing page., then It returns a section list for that page type that keeps the customer as protagonist, includes the plan, proof and at least 2 requests to act, and for pricing adds a guarantee and a frequently-asked-questions block.
- b14. Given The user wants an onboarding email sequence., when The skill drafts it., then It writes 5 emails on days 0, 2, 4, 6 and 8: deliver the promised item and set expectations; name the problem with empathy; show proof and a short process; lay out the 3-step plan with a low-commitment link; make the primary request with benefits and risk reversal.
- b15. Given The onboarding sequence is done., when The user wants an ongoing sequence., then The skill keeps a ratio of 3 helpful emails to 1 sales email, and offers helpful templates (quick tip, story with lesson, common mistake, answered question) and sales templates (problem reminder, customer result, deadline offer).
- b16. Given The user wants email subject lines or list segments., when The skill drafts them., then It aims for 40 to 50 characters, treats preview text as part of the subject, avoids spam-trigger styling, and suggests segments by behavior and by signup source with a matching content focus.
- b17. Given Subscribers have not opened email in 60 or more days., when The user asks for a re-engagement sequence., then The skill writes 3 emails on days 0, 3 and 7: a neutral check-in that asks whether the topic is still relevant with keep and unsubscribe options; a recap of the most useful past emails; a final notice that the address is removed after a stated short delay unless the reader opts to stay.
- b18. Given The user wants sales call help., when The skill drafts a discovery call., then It structures the call in this order: confirm the problem, explore the tangible, emotional and principle levels, respond with understanding and proof, present a 3-step plan, describe success and a light cost of inaction, then propose 1 concrete next step with a specific time.
- b19. Given A prospect raises an objection., when The skill writes a response., then It follows acknowledge, then ask what drives the concern, then reframe. It covers price, needing time, comparing vendors, bad timing and needing approval from others.
- b20. Given The user must present a price., when The skill drafts the price talk., then It states the cost of the problem and the expected gain first, then the price, and can offer 2 payment options.
- b21. Given The user wants the message on other channels., when The skill adapts it., then It keeps the protagonist, helper, problem, plan and stakes fixed and changes length, tone, format and entry point per channel. It gives structures for professional network posts, short-post threads, image captions, community posts, short vertical video, long-form video, webinars, testimonial interviews, podcast guest and host formats, press releases, media interviews and newsletters.
- b22. Given Content is ready to publish on any channel., when The user asks for a check., then The skill runs a pre-publish checklist: customer as protagonist, brand as helper, problem stated, plan present, success shown, clear request, tone matches the voice guide, format fits the channel.
- b23. Given A team needs one source of truth., when The user asks for a message master document., then The skill produces 1 document with 7 parts: the pitch sentence, the 3 problem levels, understanding and proof, the plan, success outcomes, failure stakes, and the primary and lower-commitment requests.

## Errors

- If the user gives no customer or offer, the skill asks for the customer type and the offer before it drafts.
- If the user lists several desires for 1 message, the skill asks the user to pick 1 or splits the work into separate messages per segment.
- If a plan has more than 4 steps, the skill compresses it to 3 or 4 and tells the user.
- If copy describes the brand as the protagonist or opens with the brand's own story, the skill flags it and rewrites from the customer's side.
- If a draft labels a paid action as free or as a low-commitment step, the skill refuses that wording and corrects the button text to match the real action.

## Invariants

- The customer is always the protagonist and the brand is always the helper.
- Each message or page has exactly 1 obvious primary request to act.
- Button text describes exactly what happens on click.
- Stakes stay brief and focus on lost opportunity, not fear campaigns.
- Urgency, deadlines, scarcity, limited spots and acting-now bonuses appear only when they are real; the skill asks the user to confirm before it includes them.
- Re-engagement emails use a neutral, respectful subject and give an easy unsubscribe option; the skill does not use guilt-based subject lines.
- In sales scripts, a follow-up on hesitation asks about the real blocker or offers useful material; any time-pressure question is used only when a real cost of delay exists.
- The skill never invents testimonials, client counts, statistics or results; it uses placeholders and asks the user to supply real proof.
- Every review states the current score out of 10 and the specific changes needed to reach 10.
- The skill describes the method in its own neutral words and does not use trademarked framework names or brand marks as its own labels.
- A book citation for further reading, if present, is a plain title and author with no shop link and no tracking tag.
- The skill contains no author biography or claims about named people.
- The skill does not route the agent to other skills that are not installed with it.

## Test scenarios

- t1. Score feature-led homepage copy. Expected: A score of 3 or less, the brand-talks-about-itself band, and edits: lead with the bookkeeper's desire, name the emotional problem, add a 3-step plan, change the button to an action verb.
- t2. Write a one-sentence pitch for a dog-walking service. Expected: 1 sentence in the we-help, who-struggle-with, so-they-can shape, under about 30 words, that a listener can repeat.
- t3. Reject a too-long plan. Expected: A 3 or 4 step plan with short verb-led names and a note that the plan was compressed.
- t4. Draft an onboarding email sequence. Expected: 5 emails on days 0, 2, 4, 6 and 8 that follow deliver, empathy, proof, plan, primary request, each with 2 or more subject line options.
- t5. Refuse a fake deadline. Expected: The skill leaves out the scarcity line and explains that urgency must be real.
- t6. Handle a price objection. Expected: An acknowledge, ask, reframe response that asks 'compared to what', names the cost of the problem, and offers an alternative plan option.
- t7. Adapt the message to a short-video channel. Expected: A script with a hook in the first 3 seconds, tension to about 15 seconds, solution to about 45 seconds and a request by 60 seconds, with the customer as protagonist.
- t8. Re-engagement tone. Expected: 3 emails on days 0, 3 and 7 with neutral subjects, clear keep and unsubscribe options, and a stated removal delay; no guilt-based subject.

## Open questions

- The mitigation record lists no supply-chain or opaque-content items for this skill, so replace_or_remove is empty. The rewrite findings for this skill are applied as invariants.
- The source keeps the method in 1 main file and 6 reference files. The writer decides whether to keep that split for progressive loading.
- The source cites 1 commercial book. The writer decides whether to keep a plain title-and-author citation or drop it, given the trademark concern.
- The source gives email benchmark ranges (open 20 to 30 percent, click 2 to 5 percent, unsubscribe under 0.5 percent, reply 1 to 3 percent) with no source. The writer decides whether to keep them as rough guides or drop them.
