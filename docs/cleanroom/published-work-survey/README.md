# Clean-room specs: published-work-survey

These specs are the only thing that crossed from the source to the writer of `published-work-survey`, `single-source-digest` and `sourced-investigation`.

- **Source:** https://github.com/Companion-Inc/feynman, MIT, commit `1cc80b35ba9ff91878f39f0698220a9eef16ba78`. Imported with `skill-intake` from the staged local bundle `2A-investigate`, sha256 `0d33782ab203`.
- **Result:** the 3 skills are not installed, because they repeat skills that exist. These skills took over the parts that they lacked:
  - [literature-survey](../../../skills/literature-survey/SKILL.md) and [research-manuscript](../../../skills/research-manuscript/SKILL.md): the health rules and the survey of a person or a group
  - [long-text-digest](../../../skills/long-text-digest/SKILL.md): approved helpers for a text of more than 20 parts
  - [evidence-investigation](../../../skills/evidence-investigation/SKILL.md): 2 rules on weak and refused sources
  - [research-ground-rules](../../../skills/research-ground-rules/SKILL.md): the plan path and the search rounds in the provenance record
- **Spec side:** analyst role workers read the source in a quarantine and wrote these files in their own words. A sanitizer checked each one for copied text and source identifiers. They describe behaviour and hold no text or code from the source.
- **Writer side:** a writer role worker that never opened the source built the skills from these files alone. A reviewer checked the skills against them.
- **Sweep:** [sweep.md](sweep.md) lists every security finding and what happened to it. [provenance.json](provenance.json) records the source.

| Spec | What it covers |
| --- | --- |
| [1-published-work-survey.md](1-published-work-survey.md) | Survey of published work on a subject, research group or scholar |
| [2-single-source-digest.md](2-single-source-digest.md) | Digest of one long source kept on disk |
| [3-sourced-investigation.md](3-sourced-investigation.md) | Sourced investigation that ends in a cited report |
