# Clean-room specs: book-made-to-stick

These specs are the only thing that crossed from the source to the writer of `book-made-to-stick` and `dev-docs-style`.

- **Source:** a local source named `marketing-2`, MIT, sha256 `1e3f017982a2`. Imported with `skill-intake`.
- **Spec side:** analyst role workers read the source in a quarantine and wrote these files in their own words. A sanitizer checked each one for copied text and source identifiers. They describe behaviour and hold no text or code from the source.
- **Writer side:** a writer role worker that never opened the source built the skills from these files alone. A reviewer checked the skills against them.
- **Sweep:** [sweep.md](sweep.md) lists every security finding and what happened to it. [provenance.json](provenance.json) records the source.

| Spec | What it covers |
| --- | --- |
| [1-developer-docs-style-audit.md](1-developer-docs-style-audit.md) | Audit, improve and write developer documentation against a public technical style guide |
| [2-sticky-message-coach.md](2-sticky-message-coach.md) | Coach that makes a message memorable and actionable |
