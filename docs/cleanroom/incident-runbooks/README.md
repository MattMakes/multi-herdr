# Clean-room specs: incident-runbooks

These specs are the only thing that crossed from the source to the writer of `incident-runbooks`, `perf-triage` and `service-observability`.

- **Source:** a local source named `skills-4`, MIT, sha256 `ac193bdf4dc9`. Imported with `skill-intake`.
- **Spec side:** analyst role workers read the source in a quarantine and wrote these files in their own words. A sanitizer checked each one for copied text and source identifiers. They describe behaviour and hold no text or code from the source.
- **Writer side:** a writer role worker that never opened the source built the skills from these files alone. A reviewer checked the skills against them.
- **Sweep:** [sweep.md](sweep.md) lists every security finding and what happened to it. [provenance.json](provenance.json) records the source.

| Spec | What it covers |
| --- | --- |
| [1-incident-response-coordination.md](1-incident-response-coordination.md) | Incident response coordination and runbook authoring guidance |
| [2-methodical-performance-rca.md](2-methodical-performance-rca.md) | Methodical performance diagnosis with resource and thread sweeps |
| [3-telemetry-instrumentation-guide.md](3-telemetry-instrumentation-guide.md) | Guidance for adding production telemetry to new code |
