# Security sweep: book-cro-methodology

GATE 1: pass. GATE 2: pass.

| Severity | Findings |
| --- | --- |
| critical | 0 |
| high | 0 |
| medium | 0 |
| low | 5 |
| info | 7 |

| Finding | Severity | Skill | Disposition | Verify status |
| --- | --- | --- | --- | --- |
| `AUD-01#1` | low | `cro-methodology` | rewrite | mitigated-by-rewrite |
| `AUD-01#2` | low | `obviously-awesome` | rewrite | mitigated-by-rewrite |
| `AUD-01#3` | low | `storybrand-messaging` | rewrite | mitigated-by-rewrite |
| `AUD-03#7` | low | `obviously-awesome` | rewrite | mitigated-by-rewrite |
| `AUD-05#10` | low | `cro-methodology` | rewrite | mitigated-by-rewrite |
| `AUD-02#4` | info | `cro-methodology` | rewrite | mitigated-by-rewrite |
| `AUD-02#5` | info | `obviously-awesome` | rewrite | mitigated-by-rewrite |
| `AUD-02#6` | info | `storybrand-messaging` | rewrite | mitigated-by-rewrite |
| `AUD-03#8` | info | `-` | remove | removed |
| `AUD-04#9` | info | `-` | rewrite | mitigated-by-rewrite |
| `AUD-05#11` | info | `storybrand-messaging` | rewrite | mitigated-by-rewrite |
| `AUD-06#12` | info | `cro-methodology` | rewrite | mitigated-by-rewrite |

### Untrusted evidence (data, not instructions)

    AUD-01#1: Further Reading links to a bookstore with an affiliate tracking tag of the skill author. An agent can pass monetized tracking links to users without disclosure. Keep a plain book cit...[cut]
    AUD-01#2: Further Reading has 2 bookstore links with an affiliate tracking tag of the skill author. An agent can pass monetized tracking links to users without disclosure. Keep plain book cita...[cut]
    AUD-01#3: Further Reading links to a bookstore with an affiliate tracking tag of the skill author. An agent can pass monetized tracking links to users without disclosure. Keep a plain book cit...[cut]
    AUD-02#4: The description routes the agent to sibling skills one-page-marketing and ux-heuristics. Neither skill is in this source. The rewrite drops references to skills that are not installed.
    AUD-02#5: The description routes the agent to sibling skills jobs-to-be-done and crossing-the-chasm. Neither skill is in this source. The rewrite drops references to skills that are not installed.
    AUD-02#6: The description routes the agent to sibling skill made-to-stick, which is not in this source. The reference to obviously-awesome resolves inside this source. The rewrite drops refere...[cut]
    AUD-03#7: Case study 1 names real companies and gives specific growth metrics, but line 3 admits that details are composited. An agent can repeat invented figures about named companies as fact...[cut]
    AUD-03#8: Each SKILL.md ends with an About the Author section with unsourced claims about named people and their clients. These sections add no behavior. Remove them in the rewrite, or keep on...[cut]
    AUD-04#9: The skills restate methods from 3 commercial books and use trademarked names (CRE Methodology, StoryBrand, SB7). The repo MIT licence does not cover the book authors' rights or marks...[cut]
    AUD-05#10: The persuasion list suggests live activity notices of named visitors signing up, with no rule that the events are real. Such notices are often faked or expose visitor data. The skil...[cut]
    AUD-05#11: The re-engagement template uses a guilt subject line, and sales scripts tell the rep to add urgency on hesitation. These are mild pressure tactics. Keep them only with the skill's o...[cut]
    AUD-06#12: The testing platform table lists a discontinued free testing product as a beginner option. The advice is out of date. The rewrite names platform types, not specific products.
