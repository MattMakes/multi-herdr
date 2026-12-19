# Clean-room specs: book-ddia-systems

These specs are the only thing that crossed from the source to the writer of `book-ddia-systems`, `book-high-perf-browser` and `book-team-topologies`.

- **Source:** a local source named `eng-3`, MIT, sha256 `97c2e59ae2c0`. Imported with `skill-intake`.
- **Spec side:** analyst role workers read the source in a quarantine and wrote these files in their own words. A sanitizer checked each one for copied text and source identifiers. They describe behaviour and hold no text or code from the source.
- **Writer side:** a writer role worker that never opened the source built the skills from these files alone. A reviewer checked the skills against them.
- **Sweep:** [sweep.md](sweep.md) lists every security finding and what happened to it. [provenance.json](provenance.json) records the source.

| Spec | What it covers |
| --- | --- |
| [1-browser-network-performance.md](1-browser-network-performance.md) | Web page speed advisor grounded in transport and browser internals |
| [2-data-layer-tradeoff-advisor.md](2-data-layer-tradeoff-advisor.md) | Data layer trade-off advisor |
| [3-team-org-design-advisor.md](3-team-org-design-advisor.md) | Advisor for designing engineering teams around flow of change |
