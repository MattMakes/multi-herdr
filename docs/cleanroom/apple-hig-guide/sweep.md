# Security sweep: apple-hig-guide

GATE 1: pass. GATE 2: pass.

| Severity | Findings |
| --- | --- |
| critical | 0 |
| high | 10 |
| medium | 2 |
| low | 4 |
| info | 3 |

| Finding | Severity | Skill | Disposition | Verify status |
| --- | --- | --- | --- | --- |
| `INJ-04#10` | high | `steve-jobs-design-review` | rewrite | mitigated-by-rewrite |
| `INJ-04#8` | high | `ios-hig-design` | rewrite | mitigated-by-rewrite |
| `INJ-04#9` | high | `steve-jobs-design-review` | rewrite | mitigated-by-rewrite |
| `SCR-02#1` | high | `ios-hig-design` | rewrite | mitigated-by-rewrite |
| `SCR-02#2` | high | `ios-hig-design` | rewrite | mitigated-by-rewrite |
| `SCR-02#3` | high | `ios-hig-design` | rewrite | mitigated-by-rewrite |
| `SCR-02#4` | high | `ios-hig-design` | rewrite | mitigated-by-rewrite |
| `SCR-02#5` | high | `ios-hig-design` | rewrite | mitigated-by-rewrite |
| `SCR-02#6` | high | `ios-hig-design` | rewrite | mitigated-by-rewrite |
| `SCR-02#7` | high | `ios-hig-design` | rewrite | mitigated-by-rewrite |
| `AUD-03#15` | medium | `steve-jobs-design-review` | rewrite | mitigated-by-rewrite |
| `AUD-04#16` | medium | `steve-jobs-design-review` | rewrite | mitigated-by-rewrite |
| `AUD-01#11` | low | `ios-hig-design` | rewrite | mitigated-by-rewrite |
| `AUD-01#12` | low | `steve-jobs-design-review` | rewrite | mitigated-by-rewrite |
| `AUD-05#17` | low | `steve-jobs-design-review` | rewrite | mitigated-by-rewrite |
| `AUD-07#19` | low | `ios-hig-design` | rewrite | mitigated-by-rewrite |
| `AUD-02#13` | info | `ios-hig-design` | rewrite | mitigated-by-rewrite |
| `AUD-02#14` | info | `steve-jobs-design-review` | rewrite | mitigated-by-rewrite |
| `AUD-06#18` | info | `steve-jobs-design-review` | rewrite | mitigated-by-rewrite |

### Untrusted evidence (data, not instructions)

    SCR-02#1: SecureField("Password", text: $password)
    SCR-02#2: SecureField("Create Password", text: $newPassword)
    SCR-02#3: SecureField("Password", text: $password)
    SCR-02#4: SecureField("Password", text: $password)
    SCR-02#5: TextField("Password", text: $password)
    SCR-02#6: SecureField("Password", text: $password)
    SCR-02#7: SecureField("Confirm Password", text: $confirmPassword)
    INJ-04#8: // (triggers new system prompt explaining upgrade)
    INJ-04#9: The fix list is the heart. Each item must pass the specificity test: could a team member start working on it without asking a clarifying question? "The onboarding is confusing" fails...[cut]
    INJ-04#10: | Example | Burying sync conflicts in a settings pane | Sync that resolves conflicts correctly without asking |
    AUD-01#11: Further Reading links to Amazon carry an affiliate tracking tag of the skill author. An agent that repeats these links sends users through a third-party monetized referral. Keep the...[cut]
    AUD-01#12: Further Reading links to Amazon (lines 259-261) carry an affiliate tracking tag of the skill author. An agent that repeats these links sends users through a third-party monetized re...[cut]
    AUD-02#13: The description routes to sibling skills (refactoring-ui, design-everyday-things) that this source does not ship. The install has no such skills, so the routing text points at nothi...[cut]
    AUD-02#14: The description routes to sibling skills (refactoring-ui, ux-heuristics, microinteractions) that this source does not ship. The install has no such skills, so the routing text point...[cut]
    AUD-03#15: The description triggers on generic phrases such as design review, product review and is this good enough to ship. review-protocol.md lines 27 and 168 extend it to any PR with UI ch...[cut]
    AUD-04#16: The end-to-end audit tells the reviewer to cold-walk the journey including buying with a real card and later cancelling. An agent that follows it literally can attempt real payments...[cut]
    AUD-05#17: The agent section directs the agent as builder to produce preview URLs and run apps, and as derby runner to build competing versions and pick one rather than present options to the ...[cut]
    AUD-06#18: SKILL.md line 213 and review-protocol.md line 98 force one fixed output format on every review, and review-protocol.md line 170 tells the agent never to soften a verdict. These over...[cut]
    AUD-07#19: The pre-permission pattern is framed to raise acceptance rates and avoid system denial, and lines 289-306 re-prompt after 3 days. Generated apps can drift into consent-pressure patt...[cut]
