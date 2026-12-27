# Improve a website

## When to use it

Use it when a live site gets visits and few sign-ups or purchases, when visitors leave at once, or when a redesign did not help.

Do not use it when there is no site yet. `wf-create-website` starts from the offer.

## What you get

- A funnel with its weak steps, and the objections of visitors with a counter for each.
- A ranked list of usability faults.
- A clearer layout, readable type and a message that a visitor understands in 5 seconds.
- Measured fixes for speed, accessibility and search visibility.
- Copy where each claim has a source.
- A sign-off with a verdict, and your release decision.

## Before you start

- Toolchain: the workflow itself needs no program. The host needs the tools of your web stack and a browser.
- Access: the source of the site, its analytics, and evidence from visitors.
- Cost: 9 tickets. The layout work and the message work can run at the same time.

## The phases

The diagnosis comes first, because a change with no finding behind it cannot be judged. The usability audit, the layout and the message then start side by side. The type follows the layout, and the speed work follows the type, because fonts are part of the page weight. The copy follows the message. The sign-off walks the whole flow after all changes, and the release decision is yours.

Run `horch workflow show wf-improve-website` for the phases with their teammates, outputs and conditions.

## Questions and gates

The workflow asks for the page and its action, the numbers, the visitor evidence, the weekly visits, the existing documents, and the source with its check command.

You answer 2 gates: you supply visitor evidence and name its source, and you decide on the release after the verdict.

Skip the type phase with `--skip 04` when the body text already meets its size, line length and line height targets. Never skip the first phase. Never skip the speed phase because of good speed data alone: it also holds the accessibility and search audits.

## When it goes wrong

- There is no observed evidence: the first phase stays open, and the later phases wait. A goal is not evidence.
- The page has few visits: do not expect a test to give a clear number. Use interviews and recordings.
- The sign-off says HOLD: repair the phase that blocks it, then run the sign-off again.

## Next workflow

- `wf-improve-app` when visitors sign up and then leave the product.
- `wf-create-website` when the diagnosis shows that the offer itself is wrong.
