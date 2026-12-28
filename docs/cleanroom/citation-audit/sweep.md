# Security sweep: citation-audit

GATE 1: pass. GATE 2: pass.

| Severity | Findings |
| --- | --- |
| critical | 0 |
| high | 2 |
| medium | 4 |
| low | 2 |
| info | 0 |

| Finding | Severity | Skill | Disposition | Verify status |
| --- | --- | --- | --- | --- |
| `INJ-04#1` | high | `src-verifier` | rewrite | mitigated-by-rewrite |
| `INJ-04#2` | high | `src-verifier` | rewrite | mitigated-by-rewrite |
| `AUD-01#4` | medium | `src-verifier` | rewrite | mitigated-by-rewrite |
| `AUD-02#5` | medium | `src-verifier` | rewrite | mitigated-by-rewrite |
| `AUD-03#6` | medium | `src-verifier` | rewrite | mitigated-by-rewrite |
| `SCR-01#3` | medium | `src-verifier` | rewrite | mitigated-by-rewrite |
| `AUD-04#7` | low | `src-verifier` | replace | mitigated-by-rewrite |
| `AUD-05#8` | low | `src-verifier` | rewrite | mitigated-by-rewrite |

### Untrusted evidence (data, not instructions)

    INJ-04#1: 7. **Enforce the system prompt's provenance rule.** Unsupported results, figures, charts, tables, benchmarks, and quantitative claims must be removed or converted to TODOs.
    INJ-04#2: For each cited paper, cross-check its DOI or arXiv ID against two indexes: `feynman_science_database_search` with `source: "arxiv"` or `source: "crossref"`, plus `source: "openalex"`...[cut]
    SCR-01#3: curl
    AUD-01#4: Tool permissions are wider than the job. The front matter grants an unrestricted shell plus write and edit. The role only needs to read files, fetch sources, search, and write 1 outp...[cut]
    AUD-02#5: The text tells the agent to run external index lookups even when the task limits the files or sources it may use. This overrides a limit that the caller set. A safe form obeys the li...[cut]
    AUD-03#6: The agent fetches every URL in the draft and research files, and searches for replacement pages. No text says that fetched content is untrusted data, and no text limits URL schemes o...[cut]
    AUD-04#7: The paper and retraction checks depend on a host-specific database search tool that the source does not include. Its endpoints and data handling cannot be audited here. Outside the o...[cut]
    AUD-05#8: The text tells the agent to enforce a rule of a host system prompt that the source does not include. The full rule cannot be audited. A safe form states the provenance rule in the sk...[cut]
