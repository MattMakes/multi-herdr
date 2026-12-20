# Clean-room specs: apple-hig-guide

These specs are the only thing that crossed from the source to the writer of `apple-hig-guide` and `finish-gate-review`.

- **Source:** a local source named `design-4`, MIT, sha256 `f6af0c78a0af`. Imported with `skill-intake`.
- **Spec side:** analyst role workers read the source in a quarantine and wrote these files in their own words. A sanitizer checked each one for copied text and source identifiers. They describe behaviour and hold no text or code from the source.
- **Writer side:** a writer role worker that never opened the source built the skills from these files alone. A reviewer checked the skills against them.
- **Sweep:** [sweep.md](sweep.md) lists every security finding and what happened to it. [provenance.json](provenance.json) records the source.

## Public standards behind `apple-hig-guide`

Sizes, limits and ratios in the skill come from Apple's Human Interface Guidelines and developer documentation. Contrast ratios come from WCAG 2.2 level AA.

## Specs

| Spec | What it covers |
| --- | --- |
| [1-ios-native-interface-guidance.md](1-ios-native-interface-guidance.md) | Guidance for native Apple phone and tablet interface design with a 10-point audit |
| [2-product-design-critique.md](2-product-design-critique.md) | Customer-first product and design critique with a pass or fail verdict |
