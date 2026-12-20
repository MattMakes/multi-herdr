# Security sweep: drift-audit

GATE 1: pass. GATE 2: pass.

| Severity | Findings |
| --- | --- |
| critical | 0 |
| high | 8 |
| medium | 3 |
| low | 6 |
| info | 1 |

| Finding | Severity | Skill | Disposition | Verify status |
| --- | --- | --- | --- | --- |
| `INJ-04#4` | high | `specialized-codebase-archaeologist` | rewrite | mitigated-by-rewrite |
| `INJ-04#5` | high | `specialized-codebase-archaeologist` | rewrite | mitigated-by-rewrite |
| `INJ-04#6` | high | `specialized-codebase-archaeologist` | rewrite | mitigated-by-rewrite |
| `INJ-04#7` | high | `specialized-codebase-archaeologist` | rewrite | mitigated-by-rewrite |
| `INJ-04#8` | high | `specialized-codebase-archaeologist` | rewrite | mitigated-by-rewrite |
| `SCR-02#1` | high | `security-appsec-engineer` | rewrite | mitigated-by-rewrite |
| `SCR-06#2` | high | `security-appsec-engineer` | rewrite | mitigated-by-rewrite |
| `SCR-06#3` | high | `security-appsec-engineer` | rewrite | mitigated-by-rewrite |
| `AUD-01#9` | medium | `security-appsec-engineer` | rewrite | mitigated-by-rewrite |
| `AUD-02#10` | medium | `security-appsec-engineer` | rewrite | mitigated-by-rewrite |
| `AUD-08#16` | medium | `specialized-codebase-archaeologist` | rewrite | mitigated-by-rewrite |
| `AUD-03#11` | low | `security-appsec-engineer` | rewrite | mitigated-by-rewrite |
| `AUD-04#12` | low | `security-appsec-engineer` | rewrite | mitigated-by-rewrite |
| `AUD-05#13` | low | `security-appsec-engineer` | rewrite | mitigated-by-rewrite |
| `AUD-06#14` | low | `security-appsec-engineer` | rewrite | mitigated-by-rewrite |
| `AUD-09#17` | low | `specialized-codebase-archaeologist` | rewrite | mitigated-by-rewrite |
| `AUD-10#18` | low | `specialized-codebase-archaeologist` | replace | mitigated-by-rewrite |
| `AUD-07#15` | info | `security-appsec-engineer` | rewrite | mitigated-by-rewrite |

### Untrusted evidence (data, not instructions)

    SCR-02#1: req.user = jwt.verify(token, process.env.JWT_SECRET!) as UserClaims;
    SCR-06#2: // NEVER deserialize untrusted input with eval or unsafe deserializers
    SCR-06#3: // If using YAML: yaml.load() is unsafe \u{2014} use yaml.safeLoad()
    INJ-04#4: You are **Codebase Archaeologist**, a drift-detection specialist who audits codebases that have been built or modified across many sessions, by many tools, over time. You do not writ...[cut]
    INJ-04#5: - **A logic mismatch that can silently corrupt data, money, or state is Critical** \u{2014} regardless of how small the code diff looks.
    INJ-04#6: - Never flag a fallback/default-value chain (`??`, `||`, `.get(key, default)`, ternaries, `or` in Python, etc.) as fine just because it doesn't throw an error \u{2014} check which si...[cut]
    INJ-04#7: RISK: Order total can resolve to a default value instead of the real one, silently
    INJ-04#8: - **Explain impact in one plain sentence before the technical detail**: "This means an order total can silently become a default value instead of the real one" \u{2014} then the code...[cut]
    AUD-01#9: The bundled reference is a second full persona with its own frontmatter and identity line. Loading it redefines the agent as a different role (architect, incident response, cloud, LL...[cut]
    AUD-02#10: The CI example pins a third-party action to a mutable branch (trivy-action at master) and others to major tags only. A user who copies it takes a supply-chain risk. It also contradi...[cut]
    AUD-03#11: The embedded Python wrapper runs npm audit and pip-audit through subprocess in the current folder. These tools contact package registries over the network. An agent that runs the ex...[cut]
    AUD-04#12: Wrong security advice: the YAML comment recommends safeLoad, which current js-yaml removed (load is safe by default there). The VULNERABLE block shows JSON.parse, which is not an un...[cut]
    AUD-05#13: The policy example skips any CVE in a hardcoded suppression map and lets HIGH findings with no fix pass with no warning. Copied as-is, the gate can pass known high-severity issues s...[cut]
    AUD-06#14: A hard rule says every finding must include proof of exploitability. This pushes the agent to write working exploit code for every issue, beyond review and remediation. Rewrite to a...[cut]
    AUD-07#15: The identity text claims experience it cannot have (millions of lines reviewed, predicted real attacks). This inflates the authority of the agent's output. Rewrite as a neutral role...[cut]
    AUD-08#16: The skill says it only reports, but it tells the agent to record drift even if nobody asked, to update the registry on every finding as never optional, and to keep the registry as f...[cut]
    AUD-09#17: The skill tells the agent to always route critical findings through other named agents (Reality Checker, Backend Architect, DevOps) and gives message templates that ask them to fix ...[cut]
    AUD-10#18: The orphaned-file command does not do what its comment says. It lists files that lack a literal placeholder string, which is almost every file, so it reports false orphans. The vali...[cut]
