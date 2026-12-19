# Clean-room specs: web-accessibility-audit

These specs are the only thing that crossed from the source to the writer of `web-accessibility-audit` and `web-discoverability`.

- **Source:** a local source named `skills-1`, MIT, sha256 `b474cda1692f`. Imported with `skill-intake`.
- **Spec side:** analyst role workers read the source in a quarantine and wrote these files in their own words. A sanitizer checked each one for copied text and source identifiers. They describe behaviour and hold no text or code from the source.
- **Writer side:** a writer role worker that never opened the source built the skills from these files alone. A reviewer checked the skills against them.
- **Sweep:** [sweep.md](sweep.md) lists every security finding and what happened to it. [provenance.json](provenance.json) records the source.

| Spec | What it covers |
| --- | --- |
| [1-ai-search-readiness.md](1-ai-search-readiness.md) | Website readiness review for AI crawlers, answer engines and browsing agents |
| [2-web-accessibility-review.md](2-web-accessibility-review.md) | Web interface accessibility review and repair |
