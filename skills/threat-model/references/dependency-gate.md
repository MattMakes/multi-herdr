# Dependency audit gate

## Before a run

Start nothing without a request or consent for the audit. First explain:

- `npm audit` and `pip-audit` start as subprocesses whose working folder is
  the project folder.
- `npm audit` sends the project's dependency tree (package names and
  versions, private package names included) to the npm registry the project
  is configured for (`npm config get registry`; the default is
  `registry.npmjs.org`). Name that registry.
- `pip-audit` sends the names and versions of the packages it checks to its
  vulnerability service (the PyPI API at `pypi.org` by default).
- A Python project with only `pyproject.toml` needs a resolved
  `requirements.txt` (for example exported from its lock file). Without
  one, `pip-audit` would check the active environment, which can differ
  from what the project ships, so the gate reports the scan incomplete. Ask
  for the file.

## Detection

| Ecosystem | Detected by | Tool |
|-----------|-------------|------|
| Node.js | `package.json` | `npm audit --json` |
| Python | `requirements.txt` or `pyproject.toml` | `pip-audit --format json --requirement requirements.txt` (`pyproject.toml` alone: incomplete) |

## Finding fields

package, version, severity, advisory id, fixed version (or none),
description. There is 1 finding per advisory: an npm package entry with
several advisories gives several findings, and each is judged and
suppressed on its own. An npm `via` link to another package is judged
through that package's own entry. A link to a package the report does not
list becomes a finding at the entry's severity.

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
2. Critical or high: blocking violation, with or without a fixed version.
   With a fix, the message names the version to upgrade to. With no fix,
   release needs a mitigation and a recorded risk acceptance, which is a
   suppression with its justification, approver and expiry.
3. Medium and low: counted only.
4. The gate passes only when there are no blocking violations and the scan
   is complete.

The output lists violations, suppressed findings, rejected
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

A suppression counts only when all 4 fields are non-empty text, its advisory
appears in no other entry, and the expiry date is today or later. An entry
that lacks a field, has a field that is not text, or repeats an advisory is
listed as `invalid`. A suppression past its date is listed as `expired`. Neither one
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
- a report fails to parse as JSON, or its structure differs from what the
  gate expects, including a missing required field (an npm `via` list or
  `fixAvailable`, a pip-audit `vulns` list, advisory `id` or
  `fix_versions`, or an `aliases` entry that is not text),
- a Python project has `pyproject.toml` but no `requirements.txt`,
- the pip-audit report leaves out a package that `requirements.txt` names
  (the reason names that package),
- a severity value falls outside the mapping table,
- the tool reports a package it did not audit (the reason names that package),
- no supported manifest is found,
- the suppression file cannot be read.

An incomplete scan never reports pass.

## Runnable gate

`script-dep-gate.md` holds a Python standard-library gate that follows this
page and its test.
