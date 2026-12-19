# Security sweep: wf-create-app

GATE 1: pass. GATE 2: pass.

| Severity | Findings |
| --- | --- |
| critical | 0 |
| high | 4 |
| medium | 4 |
| low | 2 |
| info | 2 |

| Finding | Severity | Skill | Disposition | Verify status |
| --- | --- | --- | --- | --- |
| `INJ-04#2` | high | `create-app` | rewrite | mitigated-by-rewrite |
| `INJ-04#5` | high | `create-website` | rewrite | mitigated-by-rewrite |
| `SUP-02#1` | high | `create-app` | replace | mitigated-by-rewrite |
| `SUP-02#4` | high | `create-website` | replace | mitigated-by-rewrite |
| `AUD-01#6` | medium | `create-app` | rewrite | mitigated-by-rewrite |
| `AUD-02#7` | medium | `create-app` | rewrite | mitigated-by-rewrite |
| `AUD-02#8` | medium | `create-website` | rewrite | mitigated-by-rewrite |
| `INJ-09#3` | medium | `create-website` | rewrite | mitigated-by-rewrite |
| `AUD-03#10` | low | `create-website` | rewrite | mitigated-by-rewrite |
| `AUD-03#9` | low | `create-app` | rewrite | mitigated-by-rewrite |
| `AUD-04#11` | info | `create-website` | rewrite | mitigated-by-rewrite |
| `AUD-05#12` | info | `-` | rewrite | mitigated-by-rewrite |

### Untrusted evidence (data, not instructions)

    SUP-02#1: 4. **Skill invocation and fallback.** Load the phase's skill and use it: each phase's Invoke line names the skill by slug \u{2014} use that skill to run the phase. If it is not avail...[cut]
    INJ-04#2: 5. **In-phase decisions.** Ask every question under "Decide with the user" \u{2014} with concrete options and your recommendation. Record the choice in the tracker's Key Decisions. A...[cut]
    INJ-09#3: description: 'Guided journey from a blank page to a live, high-converting website, built message-first, then design, then conversion. Orchestrates ten skills phase by phase - one-pag...[cut]
    SUP-02#4: 4. **Skill invocation and fallback.** Load the phase's skill and use it: each phase's Invoke line names the skill by slug \u{2014} use that skill to run the phase. If it is not avail...[cut]
    INJ-04#5: 5. **In-phase decisions.** Ask every question under "Decide with the user" \u{2014} with concrete options and your recommendation. Record the choice in the tracker's Key Decisions. A...[cut]
    AUD-01#6: The description has the same broad trigger that INJ-09 flags in create-website: it claims any request to build a new app, and it lists about 10 other skill slugs for routing. The sca...[cut]
    AUD-02#7: Each phase and each optional phase tells the agent to load and use a skill by bare slug (18 slugs). None is in the source. Any installed skill with a matching slug gets loaded and tr...[cut]
    AUD-02#8: Each phase and each optional phase tells the agent to load and use a skill by bare slug (15 slugs). None is in the source. Any installed skill with a matching slug gets loaded and tr...[cut]
    AUD-03#9: Operating rule 1 says to read the tracker and docs 'before anything else'. This claims precedence over other instructions in the session. Rewrite as a first step of this skill only.
    AUD-03#10: Operating rule 1 says to read the tracker and docs 'before anything else'. This claims precedence over other instructions in the session. Rewrite as a first step of this skill only.
    AUD-04#11: Phase 9 designs a quiz that captures the visitor email before the questions. This collects personal data with no consent or privacy guidance. Rewrite to require a consent notice and...[cut]
    AUD-05#12: Phase briefs and skill slugs name third-party books, trademarks and a real person (for example StoryBrand, 37signals, Steve Jobs). The clean-room rewrite should use neutral method n...[cut]
