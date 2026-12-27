# Create an application

## When to use it

Use it when you have an idea for a new application and want to test the idea before you pay for the build.

Do not use it when the application exists and has users. `wf-improve-app` and `wf-improve-code-quality` are for that.

## What you get

- The riskiest belief behind the idea, with an experiment, a pass threshold and a verdict.
- A prototype of the core flow and the verdict of real user sessions.
- An architecture whose dependencies point at the business rules, and a shared vocabulary.
- 1 thin slice of the product through each layer, with tests.
- A sizing of the load, a scope that fits a time budget, and a list of hidden complexity.

The workflow does not build the rest of the product after the first slice.

## Before you start

- Toolchain: the workflow itself needs no program. The host needs the tools of the stack that you choose.
- Access: a repository with a `docs/` folder, and people who can try a prototype. No worker acts as a user or contacts anyone. You run the experiment and the sessions.
- Cost: 10 tickets, or 11 with a native Apple client. The time between the first phases depends on your users and not on the fleet.

## The phases

The cheap questions come first. An idea that nobody wants stops before the architecture, and a flow that confuses people stops before the build. The architecture and the vocabulary come before the first slice, because names and layers are expensive to change later. The time budget cuts the scope after the slice, the sizing and the platform pass, when the real cost is visible.

Run `horch workflow show wf-create-app` for the phases with their teammates, outputs and conditions.

## Questions and gates

The workflow asks for the idea, the observed behavior behind it, the kind of project, the Apple platforms, the test users, the expected load and the repository.

Answer yes to `apple_client` only when a client for iPhone, iPad or Mac ships.

You approve 3 times, before each phase from the prototype to the architecture: the problem and the scope of the first version, the notes of the real sessions, and the go-on verdict of the experiment.

Skip the prototype and its verdict only together, with `--skip 02,03`, and only when the core flow is trivial or already tested with real users. Never skip the first phase while the idea has no behavioral evidence.

## When it goes wrong

- The experiment fails: do not open the gate. Change the idea and run the first phase again.
- The sessions say rework, or send you back to the experiment: the phase reports it and does not finish. Repair the prototype and hold new sessions.
- No users are available: the gate stays closed. Notes that a worker invented are not evidence.

## Next workflow

- `wf-release-readiness` before the first release.
- `wf-improve-app` when real users have worked with the product for some time.
- `wf-create-website` for the page that presents it.
