# Security sweep: wf-architecture-optimization

GATE 1: pass. GATE 2: pass.

| Severity | Findings |
| --- | --- |
| critical | 0 |
| high | 5 |
| medium | 4 |
| low | 2 |
| info | 2 |

| Finding | Severity | Skill | Disposition | Verify status |
| --- | --- | --- | --- | --- |
| `INJ-04#2` | high | `architecture-optimization` | rewrite | mitigated-by-rewrite |
| `INJ-04#3` | high | `architecture-optimization` | rewrite | mitigated-by-rewrite |
| `INJ-04#6` | high | `design-code-architecture` | rewrite | mitigated-by-rewrite |
| `SUP-02#1` | high | `architecture-optimization` | replace | mitigated-by-rewrite |
| `SUP-02#5` | high | `design-code-architecture` | replace | mitigated-by-rewrite |
| `AUD-01#7` | medium | `architecture-optimization` | rewrite | mitigated-by-rewrite |
| `AUD-02#8` | medium | `design-code-architecture` | rewrite | mitigated-by-rewrite |
| `AUD-03#9` | medium | `architecture-optimization` | rewrite | mitigated-by-rewrite |
| `INJ-09#4` | medium | `design-code-architecture` | rewrite | mitigated-by-rewrite |
| `AUD-04#10` | low | `architecture-optimization` | rewrite | mitigated-by-rewrite |
| `AUD-05#11` | low | `architecture-optimization` | rewrite | mitigated-by-rewrite |
| `AUD-06#12` | info | `-` | rewrite | mitigated-by-rewrite |
| `AUD-07#13` | info | `-` | rewrite | mitigated-by-rewrite |

### Untrusted evidence (data, not instructions)

    SUP-02#1: 4. **Skill invocation and fallback.** Load the phase's skill and use it: each phase's Invoke line names the skill by slug \u{2014} use that skill to run the phase. If it is not avail...[cut]
    INJ-04#2: 5. **In-phase decisions.** Ask every question under "Decide with the user" \u{2014} with concrete options and your recommendation. Record the choice in the tracker's Key Decisions. A...[cut]
    INJ-04#3: batch or join; ORMs generate these silently), missing indexes on real access paths (EXPLAIN the slow
    INJ-09#4: description: 'Guided journey from an app idea to a deliberate architecture: boundaries, domain model, data decisions, and resilience, making only the expensive-to-reverse decisions a...[cut]
    SUP-02#5: 4. **Skill invocation and fallback.** Load the phase's skill and use it: each phase's Invoke line names the skill by slug \u{2014} use that skill to run the phase. If it is not avail...[cut]
    INJ-04#6: 5. **In-phase decisions.** Ask every question under "Decide with the user" \u{2014} with concrete options and your recommendation. Record the choice in the tracker's Key Decisions. A...[cut]
    AUD-01#7: Operating rule 4 and the Optional Phases section tell the agent to load and follow any installed skill whose slug matches 1 of 12 names. None of these skills is in the source. A same...[cut]
    AUD-02#8: Operating rule 4 and the Optional Phases section tell the agent to load and follow any installed skill whose slug matches 1 of 9 names. None of these skills is in the source. A same-...[cut]
    AUD-03#9: Phase 6 and methods section 6 tell the agent to enable query logging extensions or settings on the database before the audit. The text does not limit this to a non-production databas...[cut]
    AUD-04#10: Operating rule 8, Phase 4 and methods section 4 tell the agent to revert changes and commit after each step. The text does not require user approval before a revert or a commit in t...[cut]
    AUD-05#11: Methods section 1 step 6 tells the agent to measure against a production-like data snapshot. Production data copies can hold personal data. The text gives no handling rule.
    AUD-06#12: Both descriptions and closing sections route the user to other skills that are not in the source (improve-code-quality, remove-technical-debt, improve-website, create-app, create-bu...[cut]
    AUD-07#13: Both skills create and extend up to 7 files in the project docs/ folder. Each phase requires user sign-off before a write. This side effect matches the stated purpose.
