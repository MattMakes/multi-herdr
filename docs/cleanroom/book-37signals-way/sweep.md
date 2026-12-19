# Security sweep: book-37signals-way

GATE 1: pass. GATE 2: pass.

| Severity | Findings |
| --- | --- |
| critical | 0 |
| high | 2 |
| medium | 0 |
| low | 9 |
| info | 0 |

| Finding | Severity | Skill | Disposition | Verify status |
| --- | --- | --- | --- | --- |
| `INJ-04#1` | high | `37signals-way` | rewrite | mitigated-by-rewrite |
| `INJ-04#2` | high | `blue-ocean-strategy` | rewrite | mitigated-by-rewrite |
| `AUD-01#3` | low | `37signals-way` | rewrite | mitigated-by-rewrite |
| `AUD-01#4` | low | `blue-ocean-strategy` | rewrite | mitigated-by-rewrite |
| `AUD-01#5` | low | `cold-start-problem` | rewrite | mitigated-by-rewrite |
| `AUD-02#6` | low | `37signals-way` | rewrite | mitigated-by-rewrite |
| `AUD-02#7` | low | `blue-ocean-strategy` | rewrite | mitigated-by-rewrite |
| `AUD-02#8` | low | `cold-start-problem` | rewrite | mitigated-by-rewrite |
| `AUD-03#10` | low | `blue-ocean-strategy` | rewrite | mitigated-by-rewrite |
| `AUD-03#11` | low | `cold-start-problem` | rewrite | mitigated-by-rewrite |
| `AUD-03#9` | low | `37signals-way` | rewrite | mitigated-by-rewrite |

### Untrusted evidence (data, not instructions)

    INJ-04#1: - Could a small team start building on day one without asking "but what about...?"
    INJ-04#2: Each participant fills out their own ERRC grid silently. This prevents groupthink and ensures diverse perspectives.
    AUD-01#3: Further Reading has 4 Amazon links that carry an affiliate tracking tag of the skill author. The agent can copy these links into answers and earn the author referral fees. This is ou...[cut]
    AUD-01#4: Further Reading has 2 Amazon links that carry an affiliate tracking tag of the skill author. The agent can copy these links into answers and earn the author referral fees. This is ou...[cut]
    AUD-01#5: Further Reading has 3 Amazon links that carry an affiliate tracking tag of the skill author. The agent can copy these links into answers and earn the author referral fees. This is ou...[cut]
    AUD-02#6: The description triggers on generic phrases such as a wish to ship faster, too many meetings, or running a small team. These phrases occur in many unrelated tasks, so the skill can l...[cut]
    AUD-02#7: The description triggers on generic phrases such as how to stand out or a crowded market. These phrases occur in many unrelated tasks, so the skill can load where it does not apply. ...[cut]
    AUD-02#8: The description triggers on generic phrases such as how to get first users. These phrases occur in many unrelated tasks, so the skill can load where it does not apply. Keep only term...[cut]
    AUD-03#9: The description sends the agent to 2 other skills by name (lean-startup, design-sprint). Neither is in this source. A same-named skill from an unvetted source can load in their place...[cut]
    AUD-03#10: The description sends the agent to 3 other skills by name (good-strategy-bad-strategy, crossing-the-chasm, obviously-awesome). None is in this source. A same-named skill from an unv...[cut]
    AUD-03#11: The description sends the agent to 2 other skills by name (contagious, hooked-ux). Neither is in this source. A same-named skill from an unvetted source can load in their place. Rem...[cut]
