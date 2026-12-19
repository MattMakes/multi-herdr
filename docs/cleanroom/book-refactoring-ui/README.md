# Clean-room specs: book-refactoring-ui

These specs are the only thing that crossed from the source to the writer of `book-refactoring-ui`, `book-ux-heuristics` and `book-web-typography`.

- **Source:** a local source named `design-1`, MIT, sha256 `3aa9b4ca887b`. Imported with `skill-intake`.
- **Spec side:** analyst role workers read the source in a quarantine and wrote these files in their own words. A sanitizer checked each one for copied text and source identifiers. They describe behaviour and hold no text or code from the source.
- **Writer side:** a writer role worker that never opened the source built the skills from these files alone. A reviewer checked the skills against them.
- **Sweep:** [sweep.md](sweep.md) lists every security finding and what happened to it. [provenance.json](provenance.json) records the source.

| Spec | What it covers |
| --- | --- |
| [1-ui-visual-polish.md](1-ui-visual-polish.md) | Systematic visual polish for web interfaces |
| [2-usability-heuristic-review.md](2-usability-heuristic-review.md) | Usability review of an interface with expert heuristics and a severity score |
| [3-web-type-guidance.md](3-web-type-guidance.md) | Guidance for choosing, combining and setting type on web pages |
