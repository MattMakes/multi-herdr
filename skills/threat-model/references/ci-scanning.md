# CI security scanning

## Rules for the workflow

- Trigger on pull requests that target the main branch.
- 3 separate jobs: a SAST job, a vulnerability scan of the checked-out
  files and their dependencies, and a secret scan.
- Pin every third-party action to its full 40-character commit hash. Put the
  release version in a comment after the hash. Never reference a branch or a
  bare major tag such as `@v4`.
- Any critical or high result from the vulnerability scan makes its job red.
- The secret scan checks out the full history (`fetch-depth: 0`).
- Recommend a bot that refreshes the pinned hashes (for example Dependabot
  or Renovate for GitHub Actions).

## Getting the hashes

Put a real hash for each action. If you are not certain of the current hash
of a release, do not guess one. Keep the placeholder `<40-hex commit of
vX.Y.Z>` in that line and tell the user to resolve it before merging, for
example with:

    git ls-remote https://github.com/<owner>/<repo> refs/tags/<tag>

For an annotated tag, use the hash on the line that ends in `^{}`. A
placeholder that is left in the file makes the workflow fail to start, which
is safer than a wrong pin.

## Example (GitHub Actions)

```yaml
name: pr-security-checks

on:
  pull_request:
    types: [opened, synchronize, reopened]
    branches: [main]

permissions:
  contents: read

jobs:
  code-analysis:
    name: CodeQL scan
    runs-on: ubuntu-latest
    permissions:
      contents: read
      security-events: write
    steps:
      - uses: actions/checkout@<40-hex commit of vX.Y.Z> # vX.Y.Z
      - uses: github/codeql-action/init@<40-hex commit of vX.Y.Z> # vX.Y.Z
        with:
          languages: javascript-typescript, python
      - uses: github/codeql-action/analyze@<40-hex commit of vX.Y.Z> # vX.Y.Z

  vulnerability-scan:
    runs-on: ubuntu-latest
    steps:
      - name: Check out code
        uses: actions/checkout@<40-hex commit of vX.Y.Z> # vX.Y.Z
      - uses: aquasecurity/trivy-action@<40-hex commit of vX.Y.Z> # vX.Y.Z
        with:
          scan-type: fs
          scan-ref: .
          exit-code: "1"
          severity: CRITICAL,HIGH
          ignore-unfixed: false

  leaked-secrets:
    runs-on: ubuntu-latest
    steps:
      - name: Check out full history
        uses: actions/checkout@<40-hex commit of vX.Y.Z> # vX.Y.Z
        with:
          fetch-depth: 0
      - uses: gitleaks/gitleaks-action@<40-hex commit of vX.Y.Z> # vX.Y.Z
        env:
          GITHUB_TOKEN: ${{ github.token }}
          GITLEAKS_LICENSE: ${{ secrets.GITLEAKS_LICENSE }}
```

When you give this to the user, every `<40-hex commit of vX.Y.Z>` is either a
real full hash with its version in the comment, or is named in your answer as
a pin the user must fill in. The Gitleaks action needs a license key for a
repository that an organization owns. Tell the user to get one and store it
as the `GITLEAKS_LICENSE` secret, or to use another secret scanner from the
list below. Each token and key comes from the CI platform's secret store,
which follows the secrets rule.

Other tools fit the same jobs: Semgrep for static analysis, Grype or OSV
Scanner for the vulnerability scan, TruffleHog for secrets. The pin rule is
the same for each.
