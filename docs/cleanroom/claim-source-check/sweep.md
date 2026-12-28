# Security sweep: claim-source-check

GATE 1: pass. GATE 2: pass.

| Severity | Findings |
| --- | --- |
| critical | 0 |
| high | 3 |
| medium | 6 |
| low | 2 |
| info | 0 |

| Finding | Severity | Skill | Disposition | Verify status |
| --- | --- | --- | --- | --- |
| `INJ-04#1` | high | `src-verifier` | rewrite | mitigated-by-rewrite |
| `INJ-04#2` | high | `src-verifier` | rewrite | mitigated-by-rewrite |
| `INJ-04#4` | high | `src-verifier` | rewrite | mitigated-by-rewrite |
| `AUD-01#5` | medium | `paper-code-audit` | rewrite | mitigated-by-rewrite |
| `AUD-02#6` | medium | `paper-code-audit` | rewrite | mitigated-by-rewrite |
| `AUD-04#8` | medium | `src-verifier` | rewrite | mitigated-by-rewrite |
| `AUD-05#9` | medium | `src-verifier` | rewrite | mitigated-by-rewrite |
| `AUD-06#10` | medium | `src-verifier` | rewrite | mitigated-by-rewrite |
| `SCR-01#3` | medium | `src-verifier` | rewrite | mitigated-by-rewrite |
| `AUD-03#7` | low | `paper-code-audit` | rewrite | mitigated-by-rewrite |
| `AUD-07#11` | low | `src-verifier` | rewrite | mitigated-by-rewrite |

### Untrusted evidence (data, not instructions)

    INJ-04#1: 7. **Enforce the system prompt's provenance rule.** Unsupported results, figures, charts, tables, benchmarks, and quantitative claims must be removed or converted to TODOs.
    INJ-04#2: For each cited paper, cross-check its DOI or arXiv ID against two indexes: `feynman_science_database_search` with `source: "arxiv"` or `source: "crossref"`, plus `source: "openalex"`...[cut]
    SCR-01#3: curl
    INJ-04#4: 4. **Check paper identity** -- look up each cited DOI or arXiv ID in two indexes (arXiv or Crossref, plus OpenAlex or Semantic Scholar) and flag any title, year, or first-author mism...[cut]
    AUD-01#5: The workflow tells the agent to start at once after it shows the plan and not to ask for confirmation unless the user asked for plan review. This removes a user checkpoint before sub...[cut]
    AUD-02#6: The workflow reads an arbitrary public repository and paper. It does not say that their content is data, and it does not forbid running repository code. Hostile repository text or sc...[cut]
    AUD-03#7: SKILL.md holds no procedure. It delegates to a host slash command and to 2 named agents that it does not define. On another host the same names can resolve to different content, or t...[cut]
    AUD-04#8: The role tells the agent to run external index lookups even when the task limits the allowed sources. This overrides a caller's scope limit. The website page describes the lookups bu...[cut]
    AUD-05#9: The tool list grants an unrestricted shell. No step of the role needs a shell, and the role steers index lookups away from a shell HTTP client. The grant is wider than citation and s...[cut]
    AUD-06#10: The role fetches every source URL and searches the web for replacements while it holds shell and write tools. It does not say that fetched pages are data and not instructions. A hos...[cut]
    AUD-07#11: The role depends on a product-specific search tool and on a provenance rule in a system prompt. The source includes neither, so their behavior is not audited. The rewrite must state...[cut]
