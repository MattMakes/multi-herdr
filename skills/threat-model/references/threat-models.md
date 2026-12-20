# Threat models

## Default method: STRIDE

Use this shape unless the user asks for another method or another method fits
better. Name the method at the top of the document.

```markdown
# Threat model: <system or change>

Method: STRIDE

## System overview
<What the system does, its main components, who uses it, where it runs.>

## Assets
| Asset | Data class | Why it matters |
|-------|------------|----------------|
| <asset> | public / internal / confidential / restricted | <impact if lost or changed> |

## Trust boundaries
| # | Boundary | Leaves | Enters | Data that crosses |
|---|----------|--------|--------|-------------------|
| TB1 | <name> | <side the data leaves> | <side the data enters> | <data> |

Record each direction as its own row: data that enters the trusted side,
and sensitive data that leaves it.

## STRIDE analysis
### Spoofing
| Threat | Component | Risk | Mitigation |
### Tampering
### Repudiation
### Information disclosure
### Denial of service
### Elevation of privilege

## Security requirements
1. <A requirement that a reviewer can check in code or a test can assert.>
```

Each STRIDE section has at least 1 row. Rate risk as critical, high, medium,
low or informational (see `review.md`). If a category has no credible threat,
write 1 row that says so and why.

## Questions per category

- Spoofing: How does each caller prove who it is? Can a token, cookie or API
  key be guessed, replayed or stolen?
- Tampering: Which inputs change stored state? Is data signed or checked
  where it crosses a boundary?
- Repudiation: Do security-relevant actions leave an audit record that the
  actor cannot edit?
- Information disclosure: What leaks through errors, logs, caches, URLs,
  object ids or metadata?
- Denial of service: Which requests are costly? Are there size limits, rate
  limits, timeouts and row caps?
- Elevation of privilege: Where is the role or ownership check? Can a normal
  user reach an admin path or another user's object?

## Good requirements

A requirement is good when a test can fail on it. Examples:

- "The upload endpoint rejects files over 5 MB and any type other than JPEG
  or PNG, checked from file content, with a 400 answer."
- "Every comment endpoint answers 403 unless the caller wrote the comment or
  has the moderator role."

Weak: "Uploads are secure." It names no check.

## Sketch: photo and comment site with moderators

- Assets: member accounts and password hashes (restricted), uploaded photos
  (internal until published), comments (public), moderator actions
  (internal).
- Boundaries: browser to web API, web API to photo storage, web API to
  database, moderator panel to web API (higher privilege).
- Example requirements: photo uploads limited by byte size and image type, ownership check
  on edit and delete, moderator role check on every panel route, metadata
  stripped from published photos, rate limit on comment posts.

## Other methods

- Attack trees: root node is the attacker goal, children are the ways to
  reach it, leaves are concrete steps. Mark each leaf with cost and
  likelihood. Good for one high-value asset.
- Data-flow review without STRIDE labels: fine for a small change that
  crosses 1 boundary.

State the method you chose and why.
