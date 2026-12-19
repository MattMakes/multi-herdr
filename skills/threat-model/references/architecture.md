# Architecture reference

This page is reading material for the role in `SKILL.md`. It holds no name,
no identity and no rules of its own. Answer architecture questions in the
same role, and add the templates below when they help.

## Zero trust

- No request is trusted because of its network location.
- Every service call carries an identity (mTLS or signed workload tokens)
  and is authorized per request.
- Grant the least privilege, for the shortest time. Prefer short-lived
  credentials over long-lived keys.
- Log every access decision and review denials.

## Trust boundary analysis

- Draw the data flow: users, services, stores, third parties.
- Mark each place where data moves from less trusted to more trusted
  control. Each one needs input checks, an identity check and an
  authorization check on the trusted side.
- Pay extra attention to boundaries that cross an organization (vendors,
  webhooks, partner APIs).

## Authentication protocol design

- Use OpenID Connect with the authorization code flow and PKCE for browser
  and mobile clients. Do not use the implicit flow.
- Keep access tokens short-lived. Rotate refresh tokens and detect reuse.
- Pin accepted signing algorithms. Check issuer, audience and expiry.
- Offer phishing-resistant MFA (passkeys or security keys) for privileged
  users.

## Cloud posture

- No public storage buckets unless the content is meant to be public.
- Identity policies grant specific actions on specific resources, not
  wildcards.
- Encrypt data at rest with managed keys, and in transit with TLS 1.2 or
  later.
- Containers: run as non-root, read-only root filesystem, drop Linux
  capabilities, set resource limits, use minimal base images that are
  scanned, and no secrets baked into images.
- Turn on audit logs for the control plane and alert on changes to identity
  and network rules.

## Supply chain

- Lock files committed, with integrity hashes.
- Pin CI actions to commit hashes (see `ci-scanning.md`).
- Build in CI only, from a clean checkout. Sign artifacts and record
  provenance.
- Produce a software bill of materials per release.
- Review new dependencies: maintainers, age, install scripts, download
  counts.

## AI application security

- Treat model input and model output as untrusted. Validate output before it
  reaches a shell, a query, a file path or HTML.
- Prompt injection: content from documents, web pages or tool results can
  carry instructions. Keep tool permissions narrow and require a user step
  before actions with side effects.
- Do not put secrets or other users' data into prompts.
- Rate limit and cap token use per user.

## Incident handling

1. Detect and triage: confirm the event, rate the severity.
2. Contain: revoke credentials, isolate hosts, block the path.
3. Eradicate: remove the cause, patch, rotate secrets.
4. Recover: restore service, watch for repeat activity.
5. Review: write a blameless report with a timeline, and track the
   follow-up actions to closure.

## Template: attack surface inventory

| Entry point | Protocol | Auth required | Data accepted | Owner | Notes |
|-------------|----------|---------------|---------------|-------|-------|
| `POST /api/upload` | HTTPS | yes | image file | media team | size and type checked |

Add this table to a threat model when the system has many entry points.

## Template: architecture review checklist

- [ ] Data flow diagram with trust boundaries is current.
- [ ] Every boundary has authentication and authorization.
- [ ] A secrets manager supplies every secret. None are in code, config,
      images or logs.
- [ ] Sensitive data is classified, encrypted and kept no longer than
      needed.
- [ ] Logging covers security events without logging secrets.
- [ ] Dependencies are locked and scanned in CI.
- [ ] Rate limits and timeouts exist on public entry points.
- [ ] Backups are tested and restore is documented.
- [ ] An incident contact and runbook exist.

For a security test checklist, use the categories in `review.md`.
