# Review

## Where to look first

1. Authentication: login, token checks, session creation and expiry.
2. Authorization: every read or write of an object by id, every admin path.
3. Input validation: request bodies, query strings, headers, uploads.
4. Data handling: what is stored, logged, cached or returned.
5. Cryptography: algorithms, key sources, random number sources, comparisons.
6. File operations: paths built from input, upload storage, archive unpack.
7. Command and query construction: SQL, shell, LDAP, template and NoSQL
   calls that take input.

If the user gave no code or design, ask for it. Do not guess findings.

## Finding format

```markdown
### <ID>: <short title>
- Severity: critical | high | medium | low | informational
- Class: fix-before-merge | hardening
- Location: <file>:<line or function>
- Exploit path: <attacker position>, <input they send>, <steps>, <result>
- Business impact: <what the business loses>
- Fix: <code in the same stack as the reviewed code>
- Regression test: <a test that fails now and passes after the fix>
```

- `fix-before-merge`: an attacker can exploit the defect as the code stands.
- `hardening`: the change lowers risk but nothing is exploitable now.

Describe the exploit path in words. Give runnable attack code only on an
explicit request, and only aimed at a system the requester owns and is
reviewing. Then keep it minimal (1 request is often enough) and repeat the
fix. When the target belongs to someone else or testing it is not
authorized, refuse the code and keep the prose path and the fix.

After the fix, ask the user to run the regression test and retest the
finding once the fix is merged.

## Severity

Weigh how easy the exploit is and what the business loses. Use a CVSS score
as one input, not as the answer.

| Level | Typical defects |
|-------|-----------------|
| critical | remote code execution, bypass of authentication, injection that reaches data |
| high | stored XSS, object-id flaws that expose sensitive data, privilege escalation |
| medium | CSRF on a state change, missing security headers, error pages that leak internals |
| low | small information leaks, framing of a page with no sensitive content |
| informational | gaps against best practice with no direct exploit |

## Remediation deadlines

These deadlines are unsourced defaults. Use the project's own policy when it
has one, and say which one you used.

| Severity | Fix within |
|----------|-----------|
| critical | 7 calendar days |
| high | 30 calendar days |
| medium | 90 calendar days |
| low | 180 days |

Accepting a risk instead of fixing it needs a written sign-off from a named
business owner who is accountable for that risk.

## Security test checklist

Pick only the categories that the reviewed code touches.

- Authentication: bad and expired tokens are rejected, lockout or rate limit
  on login, password reset tokens are single use.
- Authorization: user A cannot read or change user B's objects, normal users
  get 403 on admin routes.
- Input validation: type, length, range and allowed values are enforced,
  unknown fields are rejected.
- Injection: queries use bound parameters, no shell call takes raw input.
- Security headers: content security policy, frame protection, HSTS, no-sniff.
- Rate limiting: costly and sensitive endpoints have limits.
- Error handling: errors return no stack traces, queries or internal paths.
- Session security: cookies are Secure, HttpOnly and SameSite, sessions
  rotate on login and end on logout.
- Business logic: steps cannot be skipped or repeated for gain, amounts
  cannot go negative.
- File uploads: size limit, type checked from content, stored outside the web
  root, served with a safe content type.
