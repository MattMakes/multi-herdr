# Clean-room specs: book-continuous-discovery

These specs are the only thing that crossed from the source to the writer of `book-continuous-discovery`, `book-inspired-product` and `book-jobs-to-be-done`.

- **Source:** a local source named `product-1`, MIT, sha256 `005004707ed1`. Imported with `skill-intake`.
- **Spec side:** analyst role workers read the source in a quarantine and wrote these files in their own words. A sanitizer checked each one for copied text and source identifiers. They describe behaviour and hold no text or code from the source.
- **Writer side:** a writer role worker that never opened the source built the skills from these files alone. A reviewer checked the skills against them.
- **Sweep:** [sweep.md](sweep.md) lists every security finding and what happened to it. [provenance.json](provenance.json) records the source.

| Spec | What it covers |
| --- | --- |
| [1-customer-job-analysis.md](1-customer-job-analysis.md) | Customer job analysis guide |
| [2-empowered-product-team-coach.md](2-empowered-product-team-coach.md) | Coach for outcome-owning product teams and dual-track discovery |
| [3-weekly-discovery-practice.md](3-weekly-discovery-practice.md) | Coach a product team to run customer discovery as a weekly habit |
