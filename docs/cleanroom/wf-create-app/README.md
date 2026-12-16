# Clean-room specs: wf-create-app

These specs are the only thing that crossed from the source to the writer of `wf-create-app` and `wf-create-website`.

- **Source:** a local source named `flows-4`, MIT, sha256 `5d4df3248853`. Imported with `skill-intake`.
- **Spec side:** analyst role workers read the source in a quarantine and wrote these files in their own words. A sanitizer checked each one for copied text and source identifiers. They describe behaviour and hold no text or code from the source.
- **Writer side:** a writer role worker that never opened the source built the skills from these files alone. A reviewer checked the skills against them.
- **Sweep:** [sweep.md](sweep.md) lists every security finding and what happened to it. [provenance.json](provenance.json) records the source.

| Spec | What it covers |
| --- | --- |
| [1-guided-marketing-site-journey.md](1-guided-marketing-site-journey.md) | Guided, resumable journey to plan and ship a marketing website |
| [2-guided-new-app-journey.md](2-guided-new-app-journey.md) | Guided journey that takes a new application idea to a first shipped version |
