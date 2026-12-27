# Improve an application

## When to use it

Use it when a shipped application works but people find it awkward: screens confuse them, the text is unclear, or a paywall feels wrong.

Do not use it to repair code that users do not see. `wf-improve-code-quality` is for that. For a marketing page, use `wf-improve-website`.

## What you get

- The job that users hire the application for, with evidence.
- A ranked list of usability faults, and the controls that users misread.
- Better hierarchy, feedback states and wording in the product.
- Measured fixes for slow screens and accessibility faults.
- A backlog row with a success metric for each change.
- A review with a verdict, and your release decision.

## Before you start

- Toolchain: the workflow itself needs no program. The host needs the tools that build and run your application.
- Access: real user evidence, such as interviews, support requests, reviews or recordings.
- Cost: 9 tickets, or 10 with a paywall or a retention prompt.

## The phases

The job of the user comes first, because each later finding cites it. The 2 audits then run side by side: one rates faults and one looks at what users misread. The fixes go from large to small: hierarchy first, then feedback and wording. Speed and accessibility are measured on the screens that ship. The review runs in a session that built nothing, and the release decision is yours.

Run `horch workflow show wf-improve-app` for the phases with their teammates, outputs and conditions.

## Questions and gates

The workflow asks for the application and its task, the user evidence, the worst flow, the platforms, the prompts, the existing documents and the check command.

Answer yes to `paywall` when the application has a paywall, an upsell screen or a retention prompt. A phase then checks each prompt for honest claims.

You answer 2 gates: you supply the user evidence before the first phase, and you decide on the release after the verdict.

Skip the speed and accessibility phase with `--skip 08` when no part runs in a browser and users report no slow screen. Never skip the first phase.

## When it goes wrong

- You have no user evidence: keep the gate closed and collect it. A finding with no evidence is marked as assumed.
- The review says HOLD: do not release. Repair the phase that blocks it, then run the review again.
- A change has no backlog row: the review treats it as a blocker. Add the row and its metric.

## Next workflow

- `wf-release-readiness` before the improved version ships.
- `wf-improve-website` when the page that sells the application is the weak part.
