# Security sweep: slide-deck

GATE 1: pass. GATE 2: pass.

| Severity | Findings |
| --- | --- |
| critical | 0 |
| high | 0 |
| medium | 2 |
| low | 3 |
| info | 2 |

| Finding | Severity | Skill | Disposition | Verify status |
| --- | --- | --- | --- | --- |
| `AUD-01#1` | medium | `slides` | rewrite | mitigated-by-rewrite |
| `AUD-02#2` | medium | `slides` | remove | removed |
| `AUD-03#3` | low | `slides` | remove | removed |
| `AUD-04#4` | low | `slides` | remove | removed |
| `AUD-05#5` | low | `slides` | rewrite | mitigated-by-rewrite |
| `AUD-06#6` | info | `slides` | rewrite | mitigated-by-rewrite |
| `AUD-07#7` | info | `slides` | rewrite | mitigated-by-rewrite |

### Untrusted evidence (data, not instructions)

    AUD-01#1: The HTML template loads Chart.js from a public CDN with a script tag that has no integrity hash and no crossorigin attribute. Every generated deck runs remote code at view time, so a...[cut]
    AUD-02#2: Three references tell the agent to run a Python script in a sibling skill folder (../design-system/scripts/search-slides.py) and to search CSV data files. Neither the script nor the ...[cut]
    AUD-03#3: The same sibling-script command appears in slide-strategies.md line 79 and copywriting-formulas.md line 69. The template also names an embed-tokens.cjs script at line 16 of html-temp...[cut]
    AUD-04#4: The Script Paths section says the skill scripts read and write project files such as docs/, assets/design-tokens.json and src/. The source has no scripts folder. The text grants a wr...[cut]
    AUD-05#5: Routing builds a file path from the first word of the user arguments (references/{subcommand}.md) with no allowlist. A crafted word with ../ can make the agent load a file outside th...[cut]
    AUD-06#6: The background-image example points at a remote stock-photo host. Generated decks then fetch third-party images at view time, which leaks viewer IP addresses and breaks offline use. ...[cut]
    AUD-07#7: Reference headings claim 25 layouts and 25 formulas, but the files list 14 layouts and 5 formulas. The rewrite must state counts that match its content.
