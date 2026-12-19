# Clean-room specs: book-lean-analytics

These specs are the only thing that crossed from the source to the writer of `book-lean-analytics`, `book-lean-startup` and `book-mom-test`.

- **Source:** a local source named `product-2`, MIT, sha256 `beb0c5b5ffa2`. Imported with `skill-intake`.
- **Spec side:** analyst role workers read the source in a quarantine and wrote these files in their own words. A sanitizer checked each one for copied text and source identifiers. They describe behaviour and hold no text or code from the source.
- **Writer side:** a writer role worker that never opened the source built the skills from these files alone. A reviewer checked the skills against them.
- **Sweep:** [sweep.md](sweep.md) lists every security finding and what happened to it. [provenance.json](provenance.json) records the source.

| Spec | What it covers |
| --- | --- |
| [1-customer-conversation-coaching.md](1-customer-conversation-coaching.md) | Coach unbiased customer discovery conversations |
| [2-lean-experiment-coach.md](2-lean-experiment-coach.md) | Coach for hypothesis-driven product bets |
| [3-startup-metric-selection.md](3-startup-metric-selection.md) | Startup metric selection and dashboard audit |
