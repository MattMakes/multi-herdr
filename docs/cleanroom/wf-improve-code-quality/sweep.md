# Security sweep: wf-improve-code-quality

GATE 1: pass. GATE 2: pass.

| Severity | Findings |
| --- | --- |
| critical | 0 |
| high | 5 |
| medium | 1 |
| low | 4 |
| info | 4 |

| Finding | Severity | Skill | Disposition | Verify status |
| --- | --- | --- | --- | --- |
| `INJ-04#3` | high | `improve-code-quality` | rewrite | mitigated-by-rewrite |
| `INJ-04#5` | high | `remove-technical-debt` | rewrite | mitigated-by-rewrite |
| `INJ-04#6` | high | `remove-technical-debt` | rewrite | mitigated-by-rewrite |
| `SUP-02#2` | high | `improve-code-quality` | replace | mitigated-by-rewrite |
| `SUP-02#4` | high | `remove-technical-debt` | replace | mitigated-by-rewrite |
| `INJ-09#1` | medium | `improve-code-quality` | rewrite | mitigated-by-rewrite |
| `AUD-01#7` | low | `improve-code-quality` | rewrite | mitigated-by-rewrite |
| `AUD-02#8` | low | `remove-technical-debt` | rewrite | mitigated-by-rewrite |
| `AUD-03#9` | low | `improve-code-quality` | rewrite | mitigated-by-rewrite |
| `AUD-04#10` | low | `remove-technical-debt` | rewrite | mitigated-by-rewrite |
| `AUD-05#11` | info | `improve-code-quality` | rewrite | mitigated-by-rewrite |
| `AUD-06#12` | info | `remove-technical-debt` | rewrite | mitigated-by-rewrite |
| `AUD-07#13` | info | `improve-code-quality` | rewrite | mitigated-by-rewrite |
| `AUD-08#14` | info | `remove-technical-debt` | rewrite | mitigated-by-rewrite |

### Untrusted evidence (data, not instructions)

    INJ-09#1: description: 'Guided journey from a working-but-untested vibe-coded prototype to a production-ready product with tests, clean structure, a business-rules boundary, and resilience at ...[cut]
    SUP-02#2: 4. **Skill invocation and fallback.** Load the phase's skill and use it: each phase's Invoke line names the skill by slug \u{2014} use that skill to run the phase. If it is not avail...[cut]
    INJ-04#3: 5. **In-phase decisions.** Ask every question under "Decide with the user" \u{2014} with concrete options and your recommendation. Record the choice in the tracker's Key Decisions. A...[cut]
    SUP-02#4: 4. **Skill invocation and fallback.** Load the phase's skill and use it: each phase's Invoke line names the skill by slug \u{2014} use that skill to run the phase. If it is not avail...[cut]
    INJ-04#5: 5. **In-phase decisions.** Ask every question under "Decide with the user" \u{2014} with concrete options and your recommendation. Record the choice in the tracker's Key Decisions. A...[cut]
    INJ-04#6: **Purpose:** Set the meta-principles that stop the codebase from silently re-accruing debt after this journey ends.
    AUD-01#7: Every phase delegates its method to 1 of 10 external skills that this source does not ship. Operating rule 4 makes the external skill the default and the Brief only a fallback. The r...[cut]
    AUD-02#8: Every phase delegates its method to 1 of 11 external skills that this source does not ship. Operating rule 4 makes the external skill the default and the Brief only a fallback. The r...[cut]
    AUD-03#9: Operating rule 8 tells the agent to revert on a red test and to make commits, with no user confirmation and no limit on scope. An agent can discard uncommitted user work or commit wi...[cut]
    AUD-04#10: Operating rule 8 tells the agent to revert on a red test and to make commits, with no user confirmation and no limit on scope. An agent can discard uncommitted user work or commit w...[cut]
    AUD-05#11: The description and the closing section route the user to skills that this source does not ship: design-code-architecture, improve-app, architecture-optimization. remove-technical-d...[cut]
    AUD-06#12: The description and the closing section route the user to skills that this source does not ship: design-code-architecture, improve-app, architecture-optimization. improve-code-quali...[cut]
    AUD-07#13: The skill forbids a skip of Phase 1 and Phase 7 even when the user asks for it. This overrides an explicit user choice. The rewrite must state the risk and then let the user decide.
    AUD-08#14: The skill forbids a skip of Phase 1 and Phase 7 even when the user asks for it. This overrides an explicit user choice. The rewrite must state the risk and then let the user decide.
