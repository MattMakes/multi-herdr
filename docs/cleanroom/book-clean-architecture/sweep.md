# Security sweep: book-clean-architecture

GATE 1: pass. GATE 2: pass.

| Severity | Findings |
| --- | --- |
| critical | 0 |
| high | 5 |
| medium | 2 |
| low | 6 |
| info | 3 |

| Finding | Severity | Skill | Disposition | Verify status |
| --- | --- | --- | --- | --- |
| `INJ-04#1` | high | `clean-architecture` | rewrite | mitigated-by-rewrite |
| `INJ-04#3` | high | `clean-architecture` | rewrite | mitigated-by-rewrite |
| `INJ-04#4` | high | `clean-code` | rewrite | mitigated-by-rewrite |
| `INJ-04#5` | high | `software-design-philosophy` | rewrite | mitigated-by-rewrite |
| `SCR-02#2` | high | `clean-architecture` | rewrite | mitigated-by-rewrite |
| `SCR-01#6` | medium | `software-design-philosophy` | rewrite | mitigated-by-rewrite |
| `SCR-01#7` | medium | `software-design-philosophy` | rewrite | mitigated-by-rewrite |
| `AUD-01#10` | low | `software-design-philosophy` | rewrite | mitigated-by-rewrite |
| `AUD-01#8` | low | `clean-architecture` | rewrite | mitigated-by-rewrite |
| `AUD-01#9` | low | `clean-code` | rewrite | mitigated-by-rewrite |
| `AUD-02#11` | low | `clean-code` | rewrite | mitigated-by-rewrite |
| `AUD-02#12` | low | `software-design-philosophy` | rewrite | mitigated-by-rewrite |
| `AUD-04#15` | low | `clean-code` | rewrite | mitigated-by-rewrite |
| `AUD-03#13` | info | `clean-architecture` | rewrite | mitigated-by-rewrite |
| `AUD-03#14` | info | `clean-code` | rewrite | mitigated-by-rewrite |
| `AUD-05#16` | info | `-` | rewrite | mitigated-by-rewrite |

### Untrusted evidence (data, not instructions)

    INJ-04#1: | **Skipping boundaries "because it's simple"** | Coupling accumulates silently until the cost is enormous | Draw boundaries proactively at points of likely volatility |
    SCR-02#2: email_client = SendGridClient(os.environ["SENDGRID_API_KEY"])
    INJ-04#3: - No implementation should silently drop data, return stale data, or throw exceptions not defined in the interface contract
    INJ-04#4: | **Catch-and-ignore** | `catch (Exception e) { }` -- swallows all errors silently | At minimum log; usually re-throw or handle specifically |
    INJ-04#5: **Why it works:** Code can only ever record *what* it does \u{2014} never why this approach over the alternatives, or what it silently assumes. That rationale is the most perishable ...[cut]
    SCR-01#6: socket.send(data)
    SCR-01#7: socket.recv(buffer_size)
    AUD-01#8: Further Reading links carry an Amazon affiliate tag (tag=wondelai00-20). The agent can pass a monetized referral link to the user. Drop the tag or the link in the rewrite.
    AUD-01#9: 4 Further Reading links carry an Amazon affiliate tag (tag=wondelai00-20), lines 215-218. The agent can pass monetized referral links to the user. Drop the tag or the links in the rewrite.
    AUD-01#10: Further Reading link carries an Amazon affiliate tag (tag=wondelai00-20). The agent can pass a monetized referral link to the user. Drop the tag or the link in the rewrite.
    AUD-02#11: Body tells the agent to always leave code cleaner than found (Boy Scout Rule, lines 16 and 167). Applied as an agent rule, this widens edits into unrequested refactors of adjacent c...[cut]
    AUD-02#12: Body says every change must include a design improvement and refactoring is part of every feature (SKILL.md lines 153 and 189, references/strategic-programming.md line 134). As an a...[cut]
    AUD-03#13: Description points to a skill named domain-driven-design that is not in this source. The reference dangles after install. Drop it or name it as optional.
    AUD-03#14: Description points to a skill named refactoring-patterns that is not in this source. The reference dangles after install. Drop it or name it as optional.
    AUD-04#15: Example shown as a good TODO comment builds a SQL query by f-string interpolation of user_id. An agent can copy this injectable pattern. Use a parameterized query in the rewrite.
    AUD-05#16: The scanner hits INJ-04#1, INJ-04#3, INJ-04#4, INJ-04#5 match the word silently in design advice. SCR-01#6, SCR-01#7 and SCR-02#2 are illustrative code in prose. The auditor sees no...[cut]
