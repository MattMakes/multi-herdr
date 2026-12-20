# Clean-room specs: agent-evaluation

These specs are the only thing that crossed from the source to the writer of `agent-evaluation` and `property-testing`.

- **Source:** a local source named `skills-3`, MIT, sha256 `46034acdd7e9`. Imported with `skill-intake`.
- **Spec side:** analyst role workers read the source in a quarantine and wrote these files in their own words. A sanitizer checked each one for copied text and source identifiers. They describe behaviour and hold no text or code from the source.
- **Writer side:** a writer role worker that never opened the source built the skills from these files alone. A reviewer checked the skills against them.
- **Sweep:** [sweep.md](sweep.md) lists every security finding and what happened to it. [provenance.json](provenance.json) records the source.

| Spec | What it covers |
| --- | --- |
| [1-agent-eval-outcome-report.md](1-agent-eval-outcome-report.md) | Honest reporting of AI agent evaluation runs |
| [2-generative-property-tests.md](2-generative-property-tests.md) | Guide for designing generative property tests |
