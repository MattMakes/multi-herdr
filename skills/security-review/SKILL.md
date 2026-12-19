---
name: security-review
description: Use for an authorized security audit or focused review of trust boundaries, credentials, parsing, and dependencies.
---

# Security Review

Audit the assigned repository or diff and validate findings before declaring vulnerabilities. This portable workflow replaces external scripts and specialized agent fan-out with direct evidence-driven analysis.

1. Define scope, revision, languages, entry points, deployment assumptions, and assets. Map trust boundaries: external inputs, identities/roles, privileged operations, storage, network destinations, and agent/tool execution when applicable.
2. Inspect applicable areas: injection and unsafe parsing; authentication/session and object-level authorization; path traversal and file permissions; outbound request controls; cryptography and sensitive logging; configuration/secrets handling; dependency provenance and known advisories. For agent integrations, examine prompt injection paths, tool authority, untrusted skill content, and supply-chain execution. When the project states its security intent (a threat model, an ADR, a policy, a doc comment on an auth layer), compare that intent with the code by the procedure in [references/intent-vs-code.md](references/intent-vs-code.md).
3. Use available project-native scanners and lockfiles. Record exact commands and database/advisory freshness. Never expose secret values in reports or logs; record location and credential type with redacted evidence. Do not install scanners or upload repository content as an assumed audit prerequisite.
4. Deduplicate findings by vulnerable path and root cause. For each, trace attacker-controlled input to a reachable sensitive operation, inspect guards and deployment prerequisites, and actively test the false-positive explanation.
5. Assign CONFIRMED, DISMISSED, or UNVERIFIED status with evidence. State impact and likelihood separately from confidence. Use these scales:
   - Severity: `critical` gives an unauthenticated attacker code execution, full data access or credential theft; `high` gives the same with a low-privilege account or 1 realistic prerequisite, or exposes another user's data; `medium` needs several prerequisites or exposes limited data; `low` is defense in depth with no direct exploit path.
   - Confidence: `high` when the path from input to sink is traced and every guard was read; `medium` when 1 link of the path is inferred; `low` when the path rests on a scanner result or a deployment guess.
   Where useful and authorized, use a harmless local fixture to demonstrate the failure; do not probe production or external targets merely to validate a code finding.
6. Write `ai_docs/reviews/security-review.md` or the assigned artifact: scope, trust-boundary summary, tools/coverage, confirmed findings ordered by severity, exact locations, prerequisites, evidence, remediation, and unverified limitations. Preserve detailed evidence in the artifact so later summaries do not change its meaning.
7. Read the artifact back once. Check: each CONFIRMED or UNVERIFIED finding has a location, a severity, a confidence, its evidence and a remediation; each DISMISSED finding has the reason; no secret value appears.

This audit does not authorize remediation, credential rotation, external issue filing, or production exploitation. Report material findings to the orchestrator: a material finding is CONFIRMED or UNVERIFIED with severity `critical` or `high`. Send each one with `horch tell orchestrator` when you find it, and list all of them in the worker result. Missing scanner/network access limits coverage; continue the applicable source review and never equate an incomplete audit with a clean bill of health.

## Agents and secrets

Apply these rules at steps 2 to 6.

- **Untrusted input plus tool calls is high.** Text that an attacker can control (a web page, an issue, an email, a file, a dependency's README, a tool result) and that reaches a model which can call tools is a finding of severity `high` or more. A known exploit string is not a prerequisite. It is `critical` when the tools can run code, write files, send data out or spend money without a human approval step.
- **A leaked secret needs rotation at the provider.** Removing the secret from the code or rewriting git history does not fix it: clones, forks, caches and CI logs keep the old value. The remediation for a CONFIRMED secret is to revoke or rotate it at its provider, then remove it from the code. Write both in the remediation.
- **Rescan and diff fingerprints before you close.** Give each secret or scanner finding a fingerprint: file, rule and a hash of the matched value, not the line number and never the value itself. Before you mark a finding fixed, or close the audit, run the same scan again and diff the fingerprints against the first scan. A fingerprint that only moved to another line is not fixed. Record the 2 scan commands and the diff result.
- **Handle public-by-design keys on purpose.** Some keys ship to clients by design: a publishable payment key, a browser maps key, a web app config key. Do not report one as a leaked secret. Confirm from the provider's documentation that the key type is public, then check its restrictions (allowed domains or apps, scopes, quotas). Mark it DISMISSED with that evidence, or report a missing restriction as its own finding.

## Worker coordination

Follow the assigned brief and repository instructions. Load only the skill content relevant to the current task. For a material ambiguity or missing prerequisite, use `horch tell orchestrator` with a concise question, evidence, and the affected task. Continue independent work and block only the dependent action. Messaging is unavailable when `horch tell` fails 2 times or is not on the path. Then record the blocker and each material finding in the worker result. Do not wait on an interactive human prompt or add routine approval checkpoints when the work is already authorized.
