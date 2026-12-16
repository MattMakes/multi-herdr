# Re-checks and the saved record

## Re-check after new commits

Input: an earlier audit (a saved record or a report the requester
supplies) and the commits made since it.

1. List the commits since the earlier audit with read-only history queries.
2. For each finding marked resolved: confirm it is still resolved. If the
   mismatch came back, reopen it and say which commit brought it back.
3. For each open finding: check every side of the mismatch.
   - Every side changed and now agrees: mark it resolved.
   - Only some sides changed: keep it open and add the note "fix reached
     one side only", naming the side that did not change.
   - Nothing changed: keep it open.
4. For each responsibility that already had disagreeing implementations:
   check whether a new file adds another implementation. If so, add it to
   the finding and say the split grew.
5. Run passes 5 (ordering) and 6 (units) over the changed files again.
   These passes run in every audit, re-checks included.

Never mark a finding resolved until you have confirmed that every side of
it changed.

## Saved record

Write one only when the requester asks for a saved or ongoing record.

Location:

- Use the place the requester named.
- If no place was named, propose one in your reply and write nothing
  until the requester accepts it. In a fleet, send the proposal to the
  orchestrator as a message and wait for its answer.

Layout: the requester may choose a layout. If they do not, use one
Markdown file with these four sections, linked by finding ids:

```
# Drift record: <repository>

Last audit: <date> at commit <short hash>

## By finding
### F<n>: <title>
Status: open | resolved | declined
Severity, files, impact, evidence, origin period, responsibility, fix direction
Declined reason: <one line, only when declined>

## By period
### <period label> (<date range>)
Style: <dominant pattern>
Findings: F<n>, F<m>

## By responsibility
### <responsibility>
Implementations: <files>
Verdict: agree | disagree | intentionally separate
Findings: F<n>

## By risk
- Critical: F<n>, ...
- Moderate: F<n>, ...
- Cosmetic: F<n>, ...
- Unconfirmed: F<n>, ...
```

Rules:

- Keep declined findings in the record with a one-line reason. Never
  delete them.
- Update the record in place on each re-check. Keep finding ids stable.
- The record is the only file this skill ever writes. Never write into the
  audited code.

If nobody asked to keep a record on disk, return the report in the reply and
create no files.
