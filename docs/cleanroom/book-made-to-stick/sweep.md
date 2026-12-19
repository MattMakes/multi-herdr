# Security sweep: book-made-to-stick

GATE 1: pass. GATE 2: pass.

| Severity | Findings |
| --- | --- |
| critical | 0 |
| high | 4 |
| medium | 1 |
| low | 4 |
| info | 1 |

| Finding | Severity | Skill | Disposition | Verify status |
| --- | --- | --- | --- | --- |
| `INJ-04#1` | high | `technical-documentation` | rewrite | mitigated-by-rewrite |
| `SUP-02#2` | high | `technical-documentation` | replace | mitigated-by-rewrite |
| `SUP-02#3` | high | `technical-documentation` | replace | mitigated-by-rewrite |
| `SUP-02#4` | high | `technical-documentation` | replace | mitigated-by-rewrite |
| `AUD-01#5` | medium | `technical-documentation` | rewrite | mitigated-by-rewrite |
| `AUD-02#6` | low | `made-to-stick` | remove | removed |
| `AUD-02#7` | low | `technical-documentation` | remove | removed |
| `AUD-03#8` | low | `technical-documentation` | rewrite | mitigated-by-rewrite |
| `AUD-05#10` | low | `made-to-stick` | rewrite | mitigated-by-rewrite |
| `AUD-04#9` | info | `technical-documentation` | rewrite | mitigated-by-rewrite |

### Untrusted evidence (data, not instructions)

    INJ-04#1: 4. **Never buried in Changed.** A behavior change that silently alters results is breaking even when the signature is untouched.
    SUP-02#2: npm install meridian-js@4.0.0
    SUP-02#3: npx meridian lint --rule no-removed-apis
    SUP-02#4: Reinstall the previous version with `npm install meridian-js@3.4.0` and revert
    AUD-01#5: Over-broad trigger. The description claims any documentation work, including requests that name no style guide, and tells the agent to prefer this skill over editing docs unaided. Th...[cut]
    AUD-02#6: Further Reading links carry an Amazon affiliate tracking tag of the author. An agent that outputs these links sends user clicks through a third-party referral. Drop the tracking quer...[cut]
    AUD-02#7: Further Reading has 2 Amazon links with an affiliate tracking tag of the author. An agent that outputs these links sends user clicks through a third-party referral. Drop the tracking...[cut]
    AUD-03#8: The worked mini-audit holds a pipe-to-shell install line (curl of a remote script piped to sh) as a defect example. The scanner rules did not flag it. The text does not tell the agen...[cut]
    AUD-04#9: The Vale section suggests a command that downloads a third-party style package from the network into the project. It is optional guidance for the user. The rewrite must present it as...[cut]
    AUD-05#10: Guidance favors precise numbers because they seem true even when unverified. Examples attach invented outcomes to real companies (applications.md:102, credible.md:182). An agent can...[cut]
