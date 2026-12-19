# Clean-room specs: book-pragmatic-programmer

These specs are the only thing that crossed from the source to the writer of `book-pragmatic-programmer`, `book-refactoring-patterns` and `book-release-it`.

- **Source:** a local source named `eng-1`, MIT, sha256 `89788ad0231e`. Imported with `skill-intake`.
- **Spec side:** analyst role workers read the source in a quarantine and wrote these files in their own words. A sanitizer checked each one for copied text and source identifiers. They describe behaviour and hold no text or code from the source.
- **Writer side:** a writer role worker that never opened the source built the skills from these files alone. A reviewer checked the skills against them.
- **Sweep:** [sweep.md](sweep.md) lists every security finding and what happened to it. [provenance.json](provenance.json) records the source.

| Spec | What it covers |
| --- | --- |
| [1-production-resilience-review.md](1-production-resilience-review.md) | Production resilience review and design guidance |
| [2-refactoring-patterns.md](2-refactoring-patterns.md) | Smell-driven refactoring guide with a structural score |
| [3-software-craft-principles.md](3-software-craft-principles.md) | Software craft principles advisor |
