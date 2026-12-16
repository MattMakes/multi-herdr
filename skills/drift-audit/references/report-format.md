# Report format

## Finding template

```
### F<n>: <short title>

Impact: <one plain sentence on what can go wrong for users, data or money>

- Kind: logic mismatch | duplicate responsibility | unit mismatch |
  ordering assumption | double transform | doc mismatch | naming drift |
  pattern drift | unused code | unused config
- Files: <path:line>, <path:line>
- Evidence: <what each side does, in code terms>
- Severity: critical | functional | moderate | cosmetic | runtime impact
  unconfirmed
- Probable origin: <period or pattern change>, or "unknown"
- Fix direction: <the shape of a fix, not a patch>
```

Rules for a finding:

- The first line after the title is the impact, in plain words.
- Name concrete files and a concrete failure. No general impressions.
- The origin names a period or a pattern change, never a person or a tool.
- When evidence is missing, write "runtime impact unconfirmed"
  and say what evidence would settle it.

## Report layout

```
## Summary
<counts per severity, the number of handlers checked, and each pass as
run or not applicable (reason)>

## Findings
<critical first, then functional, moderate, cosmetic, then unconfirmed>

## Responsibilities with more than one implementation
- <responsibility>: <files> — agree | disagree (see F<n>) | intentionally separate

## Unused code and config (candidates, confirm before deletion)
- <path or key>: <why it looks unused>

## Doc claims the code contradicts
- <doc path>: <claim in own words> — code now <behavior> (see F<n>)

## Ordering pass
- <handler>: finding F<n> | checked, no issue (<guarantee>)

## Unit pass
- <value>: created as <unit> at <path> — consistent | see F<n>

## Cleanup order
1. Critical: F<n>, ...
2. Functional: F<n>, ...
3. Moderate: F<n>, ...
4. Cosmetic: F<n>, ...

## Suggested next steps
- F<n>: <fix | regression test | safe removal | independent second review>
```

The four views of a saved record (findings, periods, responsibilities,
risk) belong to the saved record only. A reply report uses the layout
above.
