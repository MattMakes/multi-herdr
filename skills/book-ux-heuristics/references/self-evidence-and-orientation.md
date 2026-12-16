# Self-evidence and orientation (after Steve Krug)

## Self-evidence

A page should explain itself. Flag every item that makes a person pause to
work out what it means:

- clever, cute or marketing names for ordinary things;
- invented category names the user has never seen;
- vague links ("Click here", "More", "Learn more" with no object);
- buttons whose result is unclear.

Propose labels made of a verb and an object: "Download invoice", "Add to
cart", "Cancel subscription".

Clicks are not a problem by themselves. A path is a problem only where some
step is ambiguous or leaves people unsure they are still on course.
Several easy, confident clicks beat 1 hard one.

Cut words that nobody reads:

- welcome text and "happy talk";
- instructions that people skip;
- polite filler.

Shrink long messages to the issue plus the way to fix it.
Before: "Unfortunately, it appears that something may have gone wrong while
we were processing your request. Please try again later." After, when the
decline is confirmed: "Payment failed: your card was declined. Try another
card." When the payment status is unknown: "We cannot confirm your payment.
Check your orders before you pay again."

## Trunk test

Imagine someone who arrives on a random inner page, for example from a search
engine. At a glance they must be able to answer 6 questions. Each answer comes
from a specific element.

| Question | Element that answers it |
|---|---|
| Which site is this? | Logo / site identity |
| Which page am I on? | Heading that repeats the wording of the link clicked |
| What are the main sections? | Main (global) menu |
| What can I do here? | Local menu and on-page options |
| Which part of the site am I in? | Breadcrumbs, or the current item marked in the menu |
| How do I search? | Search field |

Example: a DIY retailer shows an item page with no breadcrumb trail, no
selected state in the menu, and a title worded unlike the menu entry clicked.
Report that the person cannot see their position in the hierarchy and cannot
confirm the page name. Recommend a breadcrumb trail, a highlight on the
current section, and a heading that repeats the link text.
