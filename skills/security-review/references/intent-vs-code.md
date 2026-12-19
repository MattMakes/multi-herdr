# Intended versus implemented security

Use this procedure when the project states its security intent: a threat model, an ADR, a security policy, a README section, API docs that say "requires auth", or a doc comment on an auth layer. It finds the places where the code does less than the project says. A stated control that the code does not enforce is worse than a missing control, because readers and callers trust it.

## 1. Collect the stated intent

Read each source of intent in scope: threat models, ADRs, `SECURITY.md`, security sections of the README and docs, API reference pages, configuration docs, doc comments on auth and validation code, ticket acceptance criteria, and deploy manifests (network policies, ingress rules).

Write each security statement as 1 claim with an id:

> I1: `<actor>` cannot `<action>` on `<asset>`, because `<control>`. Stated in `<path>`.

Check: each claim has an actor, an action, an asset, a control and the path where it is stated.

## 2. Find the code that enforces each claim

For each claim, find the control in the code: the file and the symbol. Then list every entry point that reaches the asset, and trace each one to the control. Answer these questions for each claim:

- **Coverage.** Does every entry point pass through the control? Include routes, RPC methods, GraphQL resolvers, webhooks, queue consumers, scheduled jobs, CLI commands, admin tools, exports and backups.
- **Default.** Is the control on in the default configuration and in the production configuration that the repository holds?
- **Failure.** Does it fail closed when the check raises an error, times out, or its configuration is missing?
- **Subject.** Does it check the right subject: the owner of the object and the tenant, not only "the caller is signed in"?
- **Copies.** Is it the same in every copy of the path: each API version, web and mobile, the synchronous and the asynchronous path?

Check: each claim has the control location and the list of entry points that you traced.

## 3. Give each claim a verdict

| Verdict | Meaning |
|---|---|
| Enforced | Every entry point reaches the control, the control fails closed, and a test or a fixture shows the denial. |
| Partial | At least 1 entry point skips the control, or the control fails open, or it is off by default. |
| Missing | No code enforces the claim. |
| Undecidable | The code alone cannot decide it, for example the control is in infrastructure that the repository does not hold. Name what you would need. |

Check: each claim has 1 verdict and the evidence for it.

## 4. Look in the other direction

List what the code does that no intent allows: debug or test endpoints, an "if test environment" bypass, default credentials, a feature flag that skips a check, a wildcard CORS rule, an admin route outside the auth middleware. For each one, ask whether a stated claim forbids it. A behavior that contradicts a claim is a Partial verdict on that claim. A behavior that no claim covers goes in the report as a gap in the intent.

## 5. Prove each Partial and Missing verdict

Write a harmless local fixture or test that does the denied action and succeeds. Follow the fixture rule in `SKILL.md` step 5: no production systems and no external targets. When a proof is not possible, the finding stays UNVERIFIED and says why.

## 6. Report

Add a table to the audit artifact:

| Claim | Stated in | Control | Entry points traced | Verdict | Evidence | Finding |
|---|---|---|---|---|---|---|

Each Partial or Missing verdict becomes a finding in the main report, with a severity from the scale in `SKILL.md` step 5. When the code is the real design and the statement is wrong, the remediation is a correction of the document. Say so, so that nobody "fixes" the code to match a wrong claim.

## Gaps that this procedure often finds

- Authorization on the list endpoint, but not on the get-by-id endpoint of the same resource.
- A check in the client or the UI only, and not on the server.
- Auth middleware on a router, and a new route mounted outside that router.
- A rate limit on sign-in, but not on password reset or a one-time code.
- "Encrypted at rest" in the docs, and an export or a backup path that writes plain text.
- "Secrets are never logged" in the docs, and an error handler that logs whole request bodies.
- Tenant isolation through an ORM scope, and a raw query path that skips the scope.
- Webhook signature verification that runs only when the signature header is present.
