# Clean-room specs: book-clean-architecture

These specs are the only thing that crossed from the source to the writer of `book-clean-architecture`, `book-clean-code` and `book-software-design-philosophy`.

- **Source:** a local source named `eng-2`, MIT, sha256 `197aa6b54dbf`. Imported with `skill-intake`.
- **Attribution:** `book-clean-code` draws on *Clean Code* by Robert C. Martin. `book-clean-architecture` draws on *Clean Architecture* by Robert C. Martin. `book-software-design-philosophy` draws on *A Philosophy of Software Design* by John Ousterhout.
- **Spec side:** analyst role workers read the source in a quarantine and wrote these files in their own words. A sanitizer checked each one for copied text and source identifiers. They describe behaviour and hold no text or code from the source.
- **Writer side:** a writer role worker that never opened the source built the skills from these files alone. A reviewer checked the skills against them.
- **Sweep:** [sweep.md](sweep.md) lists every security finding and what happened to it. [provenance.json](provenance.json) records the source.

| Spec | What it covers |
| --- | --- |
| [1-design-complexity-review.md](1-design-complexity-review.md) | Review a software design for avoidable complexity |
| [2-layered-dependency-review.md](2-layered-dependency-review.md) | Layered architecture advisor built on inward-only dependencies |
| [3-readable-code-review.md](3-readable-code-review.md) | Readable code guidance and quality scoring |
