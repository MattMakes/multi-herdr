# Security sweep: book-refactoring-ui

GATE 1: pass. GATE 2: pass.

| Severity | Findings |
| --- | --- |
| critical | 0 |
| high | 0 |
| medium | 0 |
| low | 3 |
| info | 3 |

| Finding | Severity | Skill | Disposition | Verify status |
| --- | --- | --- | --- | --- |
| `AUD-01#1` | low | `refactoring-ui` | rewrite | mitigated-by-rewrite |
| `AUD-01#2` | low | `ux-heuristics` | rewrite | mitigated-by-rewrite |
| `AUD-01#3` | low | `web-typography` | rewrite | mitigated-by-rewrite |
| `AUD-02#4` | info | `ux-heuristics` | rewrite | mitigated-by-rewrite |
| `AUD-02#5` | info | `web-typography` | rewrite | mitigated-by-rewrite |
| `AUD-03#6` | info | `web-typography` | rewrite | mitigated-by-rewrite |

### Untrusted evidence (data, not instructions)

    AUD-01#1: The Further Reading section has 2 Amazon book links with an affiliate tracking tag of the skill author. An agent that repeats these links to users sends referral revenue to the autho...[cut]
    AUD-01#2: The Further Reading section has 2 Amazon book links with an affiliate tracking tag of the skill author. An agent that repeats these links to users sends referral revenue to the autho...[cut]
    AUD-01#3: The Further Reading section has 1 Amazon book link with an affiliate tracking tag of the skill author. An agent that repeats this link to users sends referral revenue to the author. ...[cut]
    AUD-02#4: The description points to a skill named cro-methodology. The source does not contain this skill. An agent can try to load or search for a skill that does not exist.
    AUD-02#5: The description points to a skill named top-design. The source does not contain this skill. An agent can try to load or search for a skill that does not exist.
    AUD-03#6: A link label names caniuse.com, but the link target is a different site (wakamaifondue.com, a font feature inspector). The label does not match the destination. The target looks benign.
