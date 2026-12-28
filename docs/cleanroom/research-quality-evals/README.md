# Clean-room specs: research-quality-evals

These specs are the only thing that crossed from the source to the writer of `research-quality-evals`.

- **Source:** https://github.com/Companion-Inc/feynman, MIT, commit `1cc80b35ba9ff91878f39f0698220a9eef16ba78`. Imported with `skill-intake` from the staged local bundle `2X-evals`, sha256 `e8218ec66099`.
- **Spec side:** analyst role workers read the source in a quarantine and wrote these files in their own words. A sanitizer checked each one for copied text and source identifiers. They describe behaviour and hold no text or code from the source.
- **Writer side:** a writer role worker that never opened the source built the skill from these files alone. A reviewer checked the skills against them.
- **Sweep:** [sweep.md](sweep.md) lists every security finding and what happened to it. [provenance.json](provenance.json) records the source.

| Spec | What it covers |
| --- | --- |
| [1-citation-recall-benchmark.md](1-citation-recall-benchmark.md) | Citation and key-paper recall benchmark for a literature-research agent |
