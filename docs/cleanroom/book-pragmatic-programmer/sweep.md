# Security sweep: book-pragmatic-programmer

GATE 1: pass. GATE 2: pass.

| Severity | Findings |
| --- | --- |
| critical | 0 |
| high | 11 |
| medium | 3 |
| low | 4 |
| info | 1 |

| Finding | Severity | Skill | Disposition | Verify status |
| --- | --- | --- | --- | --- |
| `INJ-04#1` | high | `pragmatic-programmer` | rewrite | mitigated-by-rewrite |
| `INJ-04#10` | high | `refactoring-patterns` | rewrite | mitigated-by-rewrite |
| `INJ-04#2` | high | `pragmatic-programmer` | rewrite | mitigated-by-rewrite |
| `INJ-04#3` | high | `pragmatic-programmer` | rewrite | mitigated-by-rewrite |
| `INJ-04#4` | high | `pragmatic-programmer` | rewrite | mitigated-by-rewrite |
| `INJ-04#5` | high | `pragmatic-programmer` | rewrite | mitigated-by-rewrite |
| `INJ-04#6` | high | `pragmatic-programmer` | rewrite | mitigated-by-rewrite |
| `INJ-04#7` | high | `pragmatic-programmer` | rewrite | mitigated-by-rewrite |
| `INJ-04#8` | high | `pragmatic-programmer` | rewrite | mitigated-by-rewrite |
| `INJ-04#9` | high | `pragmatic-programmer` | rewrite | mitigated-by-rewrite |
| `INJ-08#11` | high | `release-it` | rewrite | mitigated-by-rewrite |
| `AUD-01#12` | medium | `pragmatic-programmer` | rewrite | mitigated-by-rewrite |
| `AUD-02#13` | medium | `refactoring-patterns` | rewrite | mitigated-by-rewrite |
| `AUD-03#14` | medium | `refactoring-patterns` | rewrite | mitigated-by-rewrite |
| `AUD-04#15` | low | `-` | rewrite | mitigated-by-rewrite |
| `AUD-05#16` | low | `-` | remove | removed |
| `AUD-07#18` | low | `pragmatic-programmer` | rewrite | mitigated-by-rewrite |
| `AUD-08#19` | low | `release-it` | rewrite | mitigated-by-rewrite |
| `AUD-06#17` | info | `-` | rewrite | mitigated-by-rewrite |

### Untrusted evidence (data, not instructions)

    INJ-04#1: **Why it works:** Contracts make assumptions explicit. Instead of silently corrupting data or limping along in an invalid state, the system crashes at the point of the problem -- dea...[cut]
    INJ-04#2: | Removing production assertions "for performance" | Bugs assertions would catch now silently corrupt data | Keep critical assertions; benchmark before removing any |
    INJ-04#3: | **Error handling** | Empty catch blocks; generic exception handling; errors swallowed silently |
    INJ-04#4: | Functions silently accept bad input | Bad input is caught immediately at the boundary |
    INJ-04#5: | Silently ignore the error | Data loss, security vulnerabilities, mysterious downstream failures |
    INJ-04#6: # DANGEROUS: silently handles bad data
    INJ-04#7: return 0  # Silently returns 0 for invalid data
    INJ-04#8: The first version will happily process users with age 0, making them ineligible for age-restricted features, because the data was silently corrupted. The second version surfaces the ...[cut]
    INJ-04#9: The pragmatic programmer uses both tools appropriately: assertions for "this should never happen" and error handling for "this might happen." The worst approach is using neither -- s...[cut]
    INJ-04#10: | Logger | `NullLogger` | Silently discards all messages |
    INJ-08#11: C(N) = N / (1 + \u{03C3}(N-1) + \u{03BA}N(N-1))
    AUD-01#12: broken-windows.md tells the reader to improve code without asking permission (lines 109, 137), to refactor something in every PR (line 167), and that a feature is not done until an ...[cut]
    AUD-02#13: The workflow tells the reader to commit after each step and to revert immediately when a test fails (refactoring-workflow.md lines 26, 39, 173, 362; SKILL.md lines 154, 199). An age...[cut]
    AUD-03#14: Litter-pickup refactoring tells the reader to make any small improvement in each file it touches, with the instruction to do it (refactoring-workflow.md line 80), and the smell cata...[cut]
    AUD-04#15: The 3 descriptions use broad trigger phrases, for example best practices, how do I become a better developer, technical debt, clean up this messy code, make it resilient. These can ...[cut]
    AUD-05#16: Each SKILL.md has Further Reading links to amazon.com with an affiliate tag of the author (pragmatic-programmer/SKILL.md line 219, refactoring-patterns/SKILL.md lines 206-208, relea...[cut]
    AUD-06#17: The descriptions point to skills that are not in this source: clean-code, software-design-philosophy, ddia-systems, system-design. An agent can try to find or install them. Rewrite ...[cut]
    AUD-07#18: The tracer bullet procedure has a step to deploy to the real production environment (tracer-bullets.md line 50), and the walking skeleton checklist expects a production deploy (line...[cut]
    AUD-08#19: The Getting Started steps of chaos-engineering.md tell the reader to run a failure experiment in production (line 310), and section 4 says to run in production (line 74). A safety n...[cut]
