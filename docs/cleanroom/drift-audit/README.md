# Clean-room specs: drift-audit

These specs are the only thing that crossed from the source to the writer of `drift-audit` and `threat-model`.

- **Source:** a local source named `skills-2`, MIT, sha256 `70ce48b16406`. Imported with `skill-intake`.
- **Spec side:** analyst role workers read the source in a quarantine and wrote these files in their own words. A sanitizer checked each one for copied text and source identifiers. They describe behaviour and hold no text or code from the source.
- **Writer side:** a writer role worker that never opened the source built the skills from these files alone. A reviewer checked the skills against them.
- **Sweep:** [sweep.md](sweep.md) lists every security finding and what happened to it. [provenance.json](provenance.json) records the source.

| Spec | What it covers |
| --- | --- |
| [1-appsec-review-guidance.md](1-appsec-review-guidance.md) | Application security engineering guidance for code, designs and dependencies |
| [2-codebase-drift-audit.md](2-codebase-drift-audit.md) | Read-only audit of drift in a codebase changed over many sessions |
