# Clean-room specs: experiment-reproduction

These specs are the only thing that crossed from the source to the writer of `experiment-reproduction`, `isolated-experiment-runs`, `metric-search-loop` and `training-recipe-finder`.

- **Source:** https://github.com/Companion-Inc/feynman, MIT, commit `1cc80b35ba9ff91878f39f0698220a9eef16ba78`. Imported with `skill-intake` from the staged local bundle `1E-experiment`, sha256 `77684b09fd37`.
- **Spec side:** analyst role workers read the source in a quarantine and wrote these files in their own words. A sanitizer checked each one for copied text and source identifiers. They describe behaviour and hold no text or code from the source.
- **Writer side:** a writer role worker that never opened the source built the skills from these files alone. A reviewer checked the skills against them.
- **Sweep:** [sweep.md](sweep.md) lists every security finding and what happened to it. [provenance.json](provenance.json) records the source.

| Spec | What it covers |
| --- | --- |
| [1-container-research-runs.md](1-container-research-runs.md) | Run research code in restricted Docker containers |
| [2-metric-experiment-loop.md](2-metric-experiment-loop.md) | Approved, limited experiment loop driven by one measured metric |
| [3-result-reproduction-plan.md](3-result-reproduction-plan.md) | Plan and optionally run a reproduction of a published result |
| [4-training-setup-brief.md](4-training-setup-brief.md) | Evidence-based brief of model training setups |
