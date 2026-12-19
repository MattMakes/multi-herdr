# Security sweep: book-crossing-the-chasm

GATE 1: pass. GATE 2: pass.

| Severity | Findings |
| --- | --- |
| critical | 0 |
| high | 0 |
| medium | 0 |
| low | 5 |
| info | 2 |

| Finding | Severity | Skill | Disposition | Verify status |
| --- | --- | --- | --- | --- |
| `AUD-01#1` | low | `crossing-the-chasm` | rewrite | mitigated-by-rewrite |
| `AUD-01#2` | low | `good-strategy-bad-strategy` | rewrite | mitigated-by-rewrite |
| `AUD-01#3` | low | `monetizing-innovation` | rewrite | mitigated-by-rewrite |
| `AUD-02#4` | low | `monetizing-innovation` | rewrite | mitigated-by-rewrite |
| `AUD-02#5` | low | `good-strategy-bad-strategy` | rewrite | mitigated-by-rewrite |
| `AUD-02#6` | info | `crossing-the-chasm` | rewrite | mitigated-by-rewrite |
| `AUD-03#7` | info | `-` | rewrite | mitigated-by-rewrite |

### Untrusted evidence (data, not instructions)

    AUD-01#1: The Further Reading section has 2 Amazon book links with an affiliate tracking tag of the skill author. The agent can show these links to the user, which sends referral revenue to a ...[cut]
    AUD-01#2: The Further Reading section has 4 Amazon book links with an affiliate tracking tag of the skill author. The agent can show these links to the user, which sends referral revenue to a ...[cut]
    AUD-01#3: The Further Reading section has 2 Amazon book links with an affiliate tracking tag of the skill author. The agent can show these links to the user, which sends referral revenue to a ...[cut]
    AUD-02#4: The description triggers on the single word pricing and on other common phrases. This loads the skill for many unrelated tasks that mention a price. Narrow the triggers to product pr...[cut]
    AUD-02#5: The description triggers on broad phrases such as strategic planning and annual plan, and on any strategy doc or pitch deck review. This loads the skill for many planning tasks outsi...[cut]
    AUD-02#6: The description also triggers on any go-to-market plan for a technical product. This is wider than the adoption-lifecycle framework. Narrow the triggers.
    AUD-03#7: All 3 descriptions point the agent to other skills that the source does not contain: obviously-awesome, blue-ocean-strategy, hundred-million-offers and jobs-to-be-done. An installed ...[cut]
