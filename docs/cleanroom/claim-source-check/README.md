# Clean-room specs: claim-source-check

These specs are the only thing that crossed from the source to the writer of `claim-source-check` and `paper-code-check`.

- **Source:** https://github.com/Companion-Inc/feynman, MIT, commit `1cc80b35ba9ff91878f39f0698220a9eef16ba78`. Imported with `skill-intake` from the staged local bundle `1B-verify`, sha256 `ba53675c1313`.
- **Spec side:** analyst role workers read the source in a quarantine and wrote these files in their own words. A sanitizer checked each one for copied text and source identifiers. They describe behaviour and hold no text or code from the source.
- **Writer side:** a writer role worker that never opened the source built the skills from these files alone. A reviewer checked the skills against them.
- **Sweep:** [sweep.md](sweep.md) lists every security finding and what happened to it. [provenance.json](provenance.json) records the source.

| Spec | What it covers |
| --- | --- |
| [1-draft-citation-check.md](1-draft-citation-check.md) | Cite a written draft and check that its evidence holds |
| [2-paper-implementation-comparison.md](2-paper-implementation-comparison.md) | Compare a research paper with its published implementation |
