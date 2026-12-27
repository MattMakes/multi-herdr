# Build a backend service

This guide is for the operator of a fleet run. It helps you decide if this workflow fits, start it, and answer its questions. For the phases, teammates and outputs, run `horch workflow show wf-backend-service`.

## When to use it

Use it to build a new service or API that other programs call. The folder can be empty, or the service can be a new part of an existing repository.

Use another workflow in these cases:

- The service exists, and you add 1 capability: `wf-new-feature`.
- Only the stored data changes: `wf-data-model`.
- People use the product in a browser: `wf-web-app`.
- You want a design and no code: `wf-design-code-architecture`.

## What you get

- The service, with a test for each part of its contract.
- Time limits, retries, logs, metrics and alerts in the code.
- The records of the work in `docs/service/`: requirements, design, contract, schema, tickets, security review and test results.
- `docs/service/10-runbook.md`, for the person who runs the service.
- `docs/release-check.md`, with the migration order, the rollback steps and the open risks.
- A pull request of the run, when the repository has a remote.

The workflow does not deploy the service.

## Before you start

**Toolchain.** horch looks for `sqlite3`, because the test project of this workflow uses SQLite. Your service also needs the tools of its own language and store. Install them first. To see which tool of the list is absent, run `horch workflow check wf-backend-service --tools`.

**Repository.** The run lands its work on a git branch. In an empty folder, run `git init` and make 1 commit first.

**Check command.** The build needs 1 command that runs all tests. horch finds it for a Rust, Godot or Swift package. For another repository, pass the command with `--check`. For an empty folder, pass `sh scripts/check.sh`, and the first build ticket writes that file.

**Start.** Give your request and your answers:

```
horch workflow plan wf-backend-service --request "<what the service must do>" --answer store=yes --answer public_api=yes --answer external_calls=no --check "sh scripts/check.sh" --out ai_docs/plans/my-service/
```

Replace `my-service` with a short name for the run. For a long request, write it to a file and pass `--request @<file>`. The command writes `MAP.md` and the tickets, and starts nothing. Then tell the orchestrator to queue `ai_docs/plans/my-service/MAP.md`. You can also give the orchestrator your request and the id of this workflow, and it does these steps for you.

**Access.** Work on a local copy of the store and of each service that yours calls. No phase needs a production secret.

**Cost.** This is a long run. The estimate for a service with 2 endpoints and SQLite is 25 sessions and 85 USD at list price, with no fix round. Each fix round adds about 7 USD. A larger service has more build tickets and costs more. The estimate comes from the price of earlier sessions, not from a run of this workflow.

## The phases

The order puts the decisions that are expensive to change first.

1. **Decide.** The load and failure targets come before the design, because they choose the store and the limits. The contract and the schema both follow from the design, so they run at the same time. The tickets come last, when both are known.
2. **Build.** Each ticket is 1 slice from the request to the response, so slices can land in parallel. The work on time limits, logs and alerts starts when all slices are in, because it must treat every endpoint in the same way.
3. **Attack and prove.** The security review comes before the contract and load tests. A security fix changes the code, and the tests must measure the code that you ship.
4. **Hand over.** The runbook comes after the tests, because it uses the limits that they measured. The user docs and the release check close the work.

## Questions and gates

horch asks 3 questions before it plans:

- `store`: say `no` only when the service can lose all its data at a restart. The schema phase is then off.
- `public_api`: say `yes` when you cannot change all the clients yourself. The contract then needs rules for access, rate limits and compatible changes.
- `external_calls`: say `yes` when the service calls another service. The requirements, the design and the tests then cover a slow or absent dependency.

The run stops 1 time for your approval, before the build. Read `docs/service/02-design.md` and `docs/service/03-contract.md`, and look at the tickets in `docs/service/tickets/`. When the service has a store, also read `docs/service/04-schema.md`, because the question of the gate does not name it. This is the last cheap moment to change an endpoint, the language or the store. The gate has no time limit and no default answer.

## When it goes wrong

- **`plan` says that the repository has no stack check.** Pass `--check`, as in "Before you start".
- **You do not approve the design or the contract.** Say what must change. The build does not start. The orchestrator queues a fix, and the tickets must then match the new text.
- **horch refuses the ticket map.** A ticket names a teammate outside the team of the build phase, or has no check. The ticket writer corrects the map.
- **The contract and the schema do not fit.** The ticket writer asks before it writes the tickets. Decide which file is right, and tell the orchestrator to correct the other one.
- **The security review or the tests ask for changes.** horch adds a fix and a new review. It stops after 3 reviews, or earlier when a round does not close findings, and asks you if the run continues. Read the open lines `- [ ]` of the report first. A yes starts the next phase with these findings still open. For 1 more fix, do not say yes: tell the orchestrator to queue it.
- **A load target fails.** Look at the host and its load in `docs/service/09-tests.md`. On a busy host, measure again before you change the code. When the target itself is wrong, correct it in `docs/service/01-requirements.md`.
- **The contract is wrong during the build.** Stop the tickets that use the endpoint, correct `docs/service/03-contract.md`, and approve it again.

## Next workflow

- `wf-release-readiness` before the first release.
- `wf-security-audit` when the service holds personal data or money.
- `wf-new-feature` for the next endpoint.
- `wf-performance-fix` when a real load misses a target.
