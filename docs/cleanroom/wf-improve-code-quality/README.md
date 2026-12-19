# Clean-room specs: wf-improve-code-quality

These specs are the only thing that crossed from the source to the writer of `wf-improve-code-quality` and `wf-remove-technical-debt`.

- **Source:** a local source named `flows-1`, MIT, sha256 `95dff964413c`. Imported with `skill-intake`.
- **Spec side:** analyst role workers read the source in a quarantine and wrote these files in their own words. A sanitizer checked each one for copied text and source identifiers. They describe behaviour and hold no text or code from the source.
- **Writer side:** a writer role worker that never opened the source built the skills from these files alone. A reviewer checked the skills against them.
- **Sweep:** [sweep.md](sweep.md) lists every security finding and what happened to it. [provenance.json](provenance.json) records the source.

| Spec | What it covers |
| --- | --- |
| [1-incremental-debt-paydown.md](1-incremental-debt-paydown.md) | Incremental paydown of debt in an old codebase |
| [2-staged-code-hardening-journey.md](2-staged-code-hardening-journey.md) | Staged, resumable hardening of a young untested codebase |
