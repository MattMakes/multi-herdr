# Security sweep: wf-improve-app

GATE 1: pass. GATE 2: pass.

| Severity | Findings |
| --- | --- |
| critical | 0 |
| high | 4 |
| medium | 2 |
| low | 4 |
| info | 2 |

| Finding | Severity | Skill | Disposition | Verify status |
| --- | --- | --- | --- | --- |
| `INJ-04#2` | high | `improve-app` | rewrite | mitigated-by-rewrite |
| `INJ-04#4` | high | `improve-website` | rewrite | mitigated-by-rewrite |
| `SUP-02#1` | high | `improve-app` | replace | mitigated-by-rewrite |
| `SUP-02#3` | high | `improve-website` | replace | mitigated-by-rewrite |
| `AUD-01#5` | medium | `improve-app` | rewrite | mitigated-by-rewrite |
| `AUD-01#6` | medium | `improve-website` | rewrite | mitigated-by-rewrite |
| `AUD-02#7` | low | `improve-app` | rewrite | mitigated-by-rewrite |
| `AUD-02#8` | low | `improve-website` | rewrite | mitigated-by-rewrite |
| `AUD-03#10` | low | `improve-website` | rewrite | mitigated-by-rewrite |
| `AUD-03#9` | low | `improve-app` | rewrite | mitigated-by-rewrite |
| `AUD-04#11` | info | `improve-app` | rewrite | mitigated-by-rewrite |
| `AUD-04#12` | info | `improve-website` | rewrite | mitigated-by-rewrite |

### Untrusted evidence (data, not instructions)

    SUP-02#1: 4. **Skill invocation and fallback.** Load the phase's skill and use it: each phase's Invoke line names the skill by slug \u{2014} use that skill to run the phase. If it is not avail...[cut]
    INJ-04#2: 5. **In-phase decisions.** Ask every question under "Decide with the user" \u{2014} with concrete options and your recommendation. Record the choice in the tracker's Key Decisions. A...[cut]
    SUP-02#3: 4. **Skill invocation and fallback.** Load the phase's skill and use it: each phase's Invoke line names the skill by slug \u{2014} use that skill to run the phase. If it is not avail...[cut]
    INJ-04#4: 5. **In-phase decisions.** Ask every question under "Decide with the user" \u{2014} with concrete options and your recommendation. Record the choice in the tracker's Key Decisions. A...[cut]
    AUD-01#5: The skill delegates every phase to 9 core and 6 optional outside skills that are not in this source and are not vetted. The rule to load and use each named skill hands control to unr...[cut]
    AUD-01#6: The skill delegates every phase to 8 core and 4 optional outside skills that are not in this source and are not vetted. The rule to load and use each named skill hands control to unr...[cut]
    AUD-02#7: Operating rule 1 tells the agent to read the project docs/ tracker before anything else, and later rules write and extend files in docs/. Writes are gated by user sign-off. Rewrite: ...[cut]
    AUD-02#8: Operating rule 1 tells the agent to read the project docs/ tracker before anything else, and later rules write and extend files in docs/. Writes are gated by user sign-off. Rewrite: ...[cut]
    AUD-03#9: The description and forward routing name about 10 sibling skills (create-app, grow-app, improve-code-quality and others) that this source does not ship. The trigger scope is bounded ...[cut]
    AUD-03#10: The description and forward routing name sibling skills (create-website, grow-website, conversion-optimization and others) that this source does not ship. The trigger scope is bound...[cut]
    AUD-04#11: The reference tells the agent to copy the doc skeletons verbatim as a cross-skill heading contract. The clean-room rewrite must author its own skeletons. No security risk.
    AUD-04#12: The reference tells the agent to copy the doc skeletons verbatim as a cross-skill heading contract. The clean-room rewrite must author its own skeletons. No security risk.
