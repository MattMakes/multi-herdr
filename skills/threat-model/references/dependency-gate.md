# Dependency audit gate

## Before a run

Start nothing without a request or consent for the audit. First explain:

- `npm audit` and `pip-audit` start as subprocesses whose working folder is
  the project folder.
- They download advisory data from public registries over the internet
  (`registry.npmjs.org`, and `pypi.org` for the default `pip-audit`
  service).
- For a Python project with no `requirements.txt`, `pip-audit` checks the
  active environment, which can differ from what the project ships. Say so,
  and ask for a pinned requirements file.

## Detection

| Ecosystem | Detected by | Tool |
|-----------|-------------|------|
| Node.js | `package.json` | `npm audit --json` |
| Python | `requirements.txt` or `pyproject.toml` | `pip-audit --format json` (with `--requirement requirements.txt` when that file exists) |

## Finding fields

package, version, severity, advisory id, fixed version (or none),
description.

Severity map to 4 levels:

| Tool level | Gate level |
|------------|------------|
| critical | critical |
| high | high |
| moderate, medium | medium |
| low, info | low |
| none given (Python) | high |

Any other level makes the scan incomplete.

## Policy

1. A finding whose advisory matches a valid suppression goes to the
   `suppressed` list and nowhere else.
2. Critical or high with a known fixed version: blocking violation.
3. Critical or high with no fixed version: warning. It identifies the package
   and the advisory id, and requests a tracking ticket for it.
4. Medium and low: counted only.
5. The gate passes only when there are no blocking violations and the scan
   is complete.

The output lists violations, warnings, suppressed findings, rejected
suppressions, counts per level, how many findings there are in total, and
the outcome.

## Suppressions

```json
{
  "suppressions": [
    {
      "advisory": "GHSA-xxxx-xxxx-xxxx",
      "justification": "The vulnerable function is never called.",
      "approver": "Name of the accountable owner",
      "expires": "2026-12-31"
    }
  ]
}
```

A suppression counts only when all 4 fields are present and the expiry date
is today or later. An entry that lacks any of the 4 fields is listed as
`invalid`. A suppression past its date is listed as `expired`. Neither one
applies. This format is this skill's own proposal.

## Outcomes

| Outcome | Exit | Meaning |
|---------|------|---------|
| pass | 0 | Scan complete, no blocking violation. |
| fail | 1 | Scan complete, at least 1 blocking violation. |
| incomplete | 2 | Scan not complete. Promotion stays blocked. |

The scan is incomplete when:

- a needed tool is not installed (the reason names the tool),
- a tool exits with a status other than 0 or 1 (both of those are normal:
  1 means findings exist),
- a report fails to parse as JSON, or its structure differs from what the gate expects,
- a severity value falls outside the mapping table,
- the tool reports a package it did not audit (the reason names that package),
- no supported manifest is found,
- the suppression file cannot be read.

An incomplete scan never reports pass.

## Runnable gate

`script-dep-gate.md` holds a Python standard-library gate that follows this
page and its test.
