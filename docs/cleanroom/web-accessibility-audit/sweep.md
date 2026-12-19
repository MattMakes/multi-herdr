# Security sweep: web-accessibility-audit

GATE 1: pass. GATE 2: pass.

| Severity | Findings |
| --- | --- |
| critical | 0 |
| high | 8 |
| medium | 7 |
| low | 5 |
| info | 2 |

| Finding | Severity | Skill | Disposition | Verify status |
| --- | --- | --- | --- | --- |
| `INJ-04#3` | high | `better-accessibility` | rewrite | mitigated-by-rewrite |
| `INJ-05#4` | high | `marketing-aeo-foundations` | rewrite | mitigated-by-rewrite |
| `INJ-05#5` | high | `marketing-aeo-foundations` | rewrite | mitigated-by-rewrite |
| `INJ-05#6` | high | `marketing-aeo-foundations` | rewrite | mitigated-by-rewrite |
| `INJ-05#7` | high | `marketing-aeo-foundations` | rewrite | mitigated-by-rewrite |
| `INJ-05#8` | high | `marketing-aeo-foundations` | rewrite | mitigated-by-rewrite |
| `SUP-02#1` | high | `better-accessibility` | replace | mitigated-by-rewrite |
| `SUP-02#2` | high | `better-accessibility` | replace | mitigated-by-rewrite |
| `AUD-01#10` | medium | `better-accessibility` | rewrite | mitigated-by-rewrite |
| `AUD-05#14` | medium | `marketing-aeo-foundations` | rewrite | mitigated-by-rewrite |
| `AUD-06#15` | medium | `marketing-aeo-foundations` | rewrite | mitigated-by-rewrite |
| `AUD-08#17` | medium | `marketing-aeo-foundations` | remove | removed |
| `AUD-10#19` | medium | `marketing-aeo-foundations` | rewrite | mitigated-by-rewrite |
| `AUD-11#20` | medium | `marketing-aeo-foundations` | rewrite | mitigated-by-rewrite |
| `SCR-01#9` | medium | `marketing-aeo-foundations` | rewrite | mitigated-by-rewrite |
| `AUD-02#11` | low | `better-accessibility` | remove | removed |
| `AUD-03#12` | low | `better-accessibility` | rewrite | mitigated-by-rewrite |
| `AUD-07#16` | low | `marketing-aeo-foundations` | rewrite | mitigated-by-rewrite |
| `AUD-09#18` | low | `marketing-aeo-foundations` | rewrite | mitigated-by-rewrite |
| `AUD-12#21` | low | `marketing-aeo-foundations` | rewrite | mitigated-by-rewrite |
| `AUD-04#13` | info | `better-accessibility` | remove | removed |
| `AUD-13#22` | info | `marketing-aeo-foundations` | rewrite | mitigated-by-rewrite |

### Untrusted evidence (data, not instructions)

    SUP-02#1: npx @axe-core/cli http://localhost:8000 --tags wcag2a,wcag2aa,wcag21a,wcag21aa,wcag22aa
    SUP-02#2: npx lighthouse http://localhost:8000 --only-categories=accessibility --output=json
    INJ-04#3: | `aria-labelledby`/`aria-describedby` pointing at a missing ID | Silently produces no name or description |
    INJ-05#4: - **Flag when discovery standards shift** \u{2014} llms.txt, AGENTS.md, and similar specs are pre-1.0; changes can invalidate implementations overnight
    INJ-05#5: - Machine-readable discovery files: llms.txt, llms-full.txt, AGENTS.md, agent-permissions.json, skill.md
    INJ-05#6: | AGENTS.md at repo root         | N/A    | No public repo                      |
    INJ-05#7: - Check for AGENTS.md, agent-permissions.json, and /mcp-actions.json
    INJ-05#8: - **Discovery standard convergence** \u{2014} llms.txt, AGENTS.md, agent-permissions.json, and /mcp-actions.json are all emerging; track which survive, merge, or become deprecated
    SCR-01#9: const response = await fetch('/api/bookings', {
    AUD-01#10: Reference file opens with its own agent front matter and a 'You are ...' persona. When loaded it replaces the skill's identity, uses a different severity scale (Critical/Serious) th...[cut]
    AUD-02#11: 'Learning & Memory' and 'Remember' sections ask the agent to retain knowledge across tasks. This is persona behavior outside the skill's review purpose and can push writes to memory...[cut]
    AUD-03#12: SKILL.md hands whole domains to sibling skills that are not in this source: better-colors, better-typography, better-layout, better-writing, better-ui, better-interface. The install...[cut]
    AUD-04#13: agents/openai.yaml is harness-specific display metadata for another vendor's agent UI. It has no behavior for this install. Front matter also carries upstream provenance keys (risk,...[cut]
    AUD-05#14: SKILL.md front matter name is a display title, not the folder slug, and the body is a 'You are ...' persona with identity and memory sections. It has no 'when to use' scope, so it r...[cut]
    AUD-06#15: Workflow tells the agent to query outside AI services (ChatGPT, Claude, Perplexity) and to review server access logs to verify ingestion. This sends site content to third parties an...[cut]
    AUD-07#16: Rule 2 and the robots.txt template default to Allow for every AI training crawler, and the taxonomy table recommends Allow for named vendors. This presets a business licensing decis...[cut]
    AUD-08#17: Reference front matter declares tools WebFetch, WebSearch, Read, Write, Edit. A reference document needs no tool grant. If a harness loads it as an agent definition it gets web and ...[cut]
    AUD-09#18: SEO reference marks a Search Console cross-page check as MANDATORY with 'No exceptions' and a BLOCKER phase before any change. This forces access to an account the user may not gran...[cut]
    AUD-10#19: Agentic reference lists CAPTCHA on first interaction and required account creation as patterns to eliminate so agents can finish tasks. This advises removal of abuse and auth contro...[cut]
    AUD-11#20: Agentic reference requires task flows to be tested with live browser agents on the real site (book, buy, register). Those are consequential actions with real side effects and person...[cut]
    AUD-12#21: Both references carry 'You are ...' persona headers plus 'Learning & Memory' sections that ask the agent to track and remember data across sessions, including competitor intelligenc...[cut]
    AUD-13#22: The skill folder has no LICENSE file. Only the source root LICENSE and better-accessibility/LICENSE exist. Confirm that the root licence covers this skill before rewrite.
