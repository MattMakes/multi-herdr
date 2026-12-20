# Security sweep: book-hooked-ux

GATE 1: pass. GATE 2: pass.

| Severity | Findings |
| --- | --- |
| critical | 0 |
| high | 0 |
| medium | 3 |
| low | 4 |
| info | 2 |

| Finding | Severity | Skill | Disposition | Verify status |
| --- | --- | --- | --- | --- |
| `AUD-03#3` | medium | `hooked-ux` | rewrite | mitigated-by-rewrite |
| `AUD-04#4` | medium | `hooked-ux` | rewrite | mitigated-by-rewrite |
| `AUD-06#6` | medium | `improve-retention` | rewrite | mitigated-by-rewrite |
| `AUD-01#1` | low | `hooked-ux` | rewrite | mitigated-by-rewrite |
| `AUD-02#2` | low | `improve-retention` | rewrite | mitigated-by-rewrite |
| `AUD-05#5` | low | `hooked-ux` | rewrite | mitigated-by-rewrite |
| `AUD-07#7` | low | `improve-retention` | rewrite | mitigated-by-rewrite |
| `AUD-08#8` | info | `-` | rewrite | mitigated-by-rewrite |
| `AUD-09#9` | info | `-` | rewrite | mitigated-by-rewrite |

### Untrusted evidence (data, not instructions)

    AUD-01#1: The Further Reading book links carry an affiliate tracking tag in the query string. An agent that cites these links in its output earns referral money for the skill author. This is m...[cut]
    AUD-02#2: The Further Reading book links carry an affiliate tracking tag in the query string. An agent that cites these links in its output earns referral money for the skill author. This is m...[cut]
    AUD-03#3: The reward reference lists loot boxes and slot-machine variable-ratio rewards as a product use, and lists infinite scroll and limited offers as design patterns, with no link to the e...[cut]
    AUD-04#4: The product reference presents guilt, appearance concerns, streak anxiety and sunk cost as internal triggers and investments to design for (lines 143, 213, 219). Health and education...[cut]
    AUD-05#5: The case-study reference names manufactured urgency as a pattern that makes a product work, with no ethics note. ethical-boundaries.md classes manufactured urgency as exploitative. M...[cut]
    AUD-06#6: The Gravity Well pattern advises switching costs that rise so that leaving becomes harder over time. This is a lock-in dark pattern. It conflicts with the hooked-ux boundary against ...[cut]
    AUD-07#7: The motivation booster tables recommend loss aversion, streak fear and peer comparison at the deepest motivation dip (lines 139, 143, 152, 153). The SKILL.md condition that a fear mo...[cut]
    AUD-08#8: The two descriptions point to sibling skills that are not in this source tree: hooked-ux names contagious, improve-retention names drive-motivation. An installed copy refers to skill...[cut]
    AUD-09#9: Both descriptions add an 'Also trigger when' list of activation phrases. The lists stay inside product engagement and retention work and do not claim every task. Keep the scope narro...[cut]
