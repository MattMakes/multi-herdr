# Clean-room specs: book-hooked-ux

These specs are the only thing that crossed from the source to the writer of `book-hooked-ux` and `book-tiny-habits`.

- **Source:** a local source named `design-3`, MIT, sha256 `64ee660d9927`. Imported with `skill-intake`.
- **Spec side:** analyst role workers read the source in a quarantine and wrote these files in their own words. A sanitizer checked each one for copied text and source identifiers. They describe behaviour and hold no text or code from the source.
- **Writer side:** a writer role worker that never opened the source built the skills from these files alone. A reviewer checked the skills against them.
- **Sweep:** [sweep.md](sweep.md) lists every security finding and what happened to it. [provenance.json](provenance.json) records the source.

The public book behind `book-hooked-ux` is *Hooked* by Nir Eyal (co-written with Ryan Hoover): the source of the Hook Model, the Manipulation Matrix, the Habit Zone and the Habit Path. The habit-rate bands, the 30-day cue point and the 60-second first act are rules of thumb with no source.

| Spec | What it covers |
| --- | --- |
| [1-habit-loop-design.md](1-habit-loop-design.md) | Habit loop design and scoring guide for product teams |
| [2-retention-behavior-diagnosis.md](2-retention-behavior-diagnosis.md) | Retention diagnosis through motivation, ease and cues |
