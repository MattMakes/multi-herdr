# Create a website

## When to use it

Use it for a new promotional website or 1 landing page, when the folder is empty or the old page is thrown away.

Do not use it for a live site that converts poorly. `wf-improve-website` starts from its visitors.

## What you get

- The customer, the positioning and 1 job for each page.
- Copy whose claims you can prove, with the source of each figure.
- A visual direction, a type system and a component kit in code.
- Pages that were audited for usability and WCAG 2.2 AA, with the conversion goal tracked.
- A design review with a verdict, and its cuts applied.

The workflow does not publish the site.

## Before you start

- Toolchain: the workflow itself needs no program. The host needs the tools of your web stack and a browser to look at the pages.
- Access: the true facts about the product, such as reviews, results and logos that you may use.
- Cost: 10 tickets, plus 1 for a lead quiz and 1 for discoverability. They run one after the other.

## The phases

The message comes before the look, and the look before the code. A page that is styled first hides a weak offer. The type and the component kit come before the pages are audited, so that a fix lands in 1 place. The review comes after everything a visitor can see, in a session that did not build the site. The last phase applies the cuts that you approved.

Run `horch workflow show wf-create-website` for the phases with their teammates, outputs and conditions.

## Questions and gates

The workflow asks for the offer, the earlier documents, the conversion goal, the size of the site, the stack, the real proof, the weight of visual craft and the pages that must be found.

Answer yes to `lead_quiz` only when the goal is a quiz lead. Answer yes to `must_be_found` when search engines or AI crawlers must find the site.

You approve 2 times: the audience and the claims before the message is written, and the cuts and blocking fixes before they are applied.

Skip the first phase only when earlier documents already settle the segment, the customer and the difference from others. Never skip the component kit or the last 2 phases. The last 2 are the gate before publishing.

## When it goes wrong

- A claim has no proof: cut it. The copy phase publishes only figures that you can vouch for.
- The review says HOLD: the last phase applies the blocking fixes and reviews the site again. It passes only with each box checked.
- The accessibility audit finds many faults of 1 kind: fix the component and not each page.

## Next workflow

- `wf-improve-website` when the site has visitors and numbers.
- `wf-release-readiness` when the site ships as part of a larger release.
