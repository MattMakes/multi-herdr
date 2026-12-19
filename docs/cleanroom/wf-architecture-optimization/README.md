# Clean-room specs: wf-architecture-optimization

These specs are the only thing that crossed from the source to the writer of `wf-architecture-optimization` and `wf-design-code-architecture`.

- **Source:** a local source named `flows-2`, MIT, sha256 `f522ac1e40e9`. Imported with `skill-intake`.
- **Spec side:** analyst role workers read the source in a quarantine and wrote these files in their own words. A sanitizer checked each one for copied text and source identifiers. They describe behaviour and hold no text or code from the source.
- **Writer side:** a writer role worker that never opened the source built the skills from these files alone. A reviewer checked the skills against them.
- **Sweep:** [sweep.md](sweep.md) lists every security finding and what happened to it. [provenance.json](provenance.json) records the source.

| Spec | What it covers |
| --- | --- |
| [1-guided-new-app-architecture.md](1-guided-new-app-architecture.md) | Guided architecture design for a new application |
| [2-guided-speed-and-structure-overhaul.md](2-guided-speed-and-structure-overhaul.md) | Guided overhaul of an existing codebase for speed, clean structure and readability |
