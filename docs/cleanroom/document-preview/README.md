# Clean-room specs: document-preview

These specs are the only thing that crossed from the source to the writer of `document-preview`, `research-manuscript`, `research-records` and `session-lookup`.

- **Source:** https://github.com/Companion-Inc/feynman, MIT, commit `1cc80b35ba9ff91878f39f0698220a9eef16ba78`. Imported with `skill-intake` from the staged local bundle `1C-write`, sha256 `d9f8807979e8`.
- **Spec side:** analyst role workers read the source in a quarantine and wrote these files in their own words. A sanitizer checked each one for copied text and source identifiers. They describe behaviour and hold no text or code from the source.
- **Writer side:** a writer role worker that never opened the source built the skills from these files alone. A reviewer checked the skills against them.
- **Sweep:** [sweep.md](sweep.md) lists every security finding and what happened to it. [provenance.json](provenance.json) records the source.

| Spec | What it covers |
| --- | --- |
| [1-dated-work-record.md](1-dated-work-record.md) | Dated record of a working session |
| [2-document-render.md](2-document-render.md) | Render a written document for review |
| [3-evidence-bound-paper-draft.md](3-evidence-bound-paper-draft.md) | Evidence-bound paper draft from collected notes |
| [4-past-session-lookup.md](4-past-session-lookup.md) | Lookup of past research sessions |
