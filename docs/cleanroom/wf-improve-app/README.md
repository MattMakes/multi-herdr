# Clean-room specs: wf-improve-app

These specs are the only thing that crossed from the source to the writer of `wf-improve-app` and `wf-improve-website`.

- **Source:** a local source named `flows-3`, MIT, sha256 `77712b721a7d`. Imported with `skill-intake`.
- **Spec side:** analyst role workers read the source in a quarantine and wrote these files in their own words. A sanitizer checked each one for copied text and source identifiers. They describe behaviour and hold no text or code from the source.
- **Writer side:** a writer role worker that never opened the source built the skills from these files alone. A reviewer checked the skills against them.
- **Sweep:** [sweep.md](sweep.md) lists every security finding and what happened to it. [provenance.json](provenance.json) records the source.

| Spec | What it covers |
| --- | --- |
| [1-product-experience-journey.md](1-product-experience-journey.md) | Guided, resumable experience-improvement journey for a working app |
| [2-site-conversion-journey.md](2-site-conversion-journey.md) | Resumable guided journey to fix a marketing site that does not convert |
