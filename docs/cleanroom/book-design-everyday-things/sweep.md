# Security sweep: book-design-everyday-things

GATE 1: pass. GATE 2: pass.

| Severity | Findings |
| --- | --- |
| critical | 0 |
| high | 5 |
| medium | 0 |
| low | 3 |
| info | 6 |

| Finding | Severity | Skill | Disposition | Verify status |
| --- | --- | --- | --- | --- |
| `INJ-04#1` | high | `design-everyday-things` | rewrite | mitigated-by-rewrite |
| `INJ-04#2` | high | `design-everyday-things` | rewrite | mitigated-by-rewrite |
| `INJ-04#3` | high | `design-everyday-things` | rewrite | mitigated-by-rewrite |
| `INJ-04#4` | high | `design-everyday-things` | rewrite | mitigated-by-rewrite |
| `INJ-04#5` | high | `design-everyday-things` | rewrite | mitigated-by-rewrite |
| `AUD-01#6` | low | `design-everyday-things` | remove | removed |
| `AUD-01#7` | low | `lean-ux` | remove | removed |
| `AUD-01#8` | low | `microinteractions` | remove | removed |
| `AUD-02#10` | info | `lean-ux` | rewrite | mitigated-by-rewrite |
| `AUD-02#11` | info | `microinteractions` | rewrite | mitigated-by-rewrite |
| `AUD-02#9` | info | `design-everyday-things` | rewrite | mitigated-by-rewrite |
| `AUD-03#12` | info | `design-everyday-things` | rewrite | mitigated-by-rewrite |
| `AUD-03#13` | info | `lean-ux` | rewrite | mitigated-by-rewrite |
| `AUD-03#14` | info | `microinteractions` | rewrite | mitigated-by-rewrite |

### Untrusted evidence (data, not instructions)

    INJ-04#1: 2. **Automation acts silently**: The system transitions modes without alerting the pilot. A critical mode change (like autothrottle disconnection) may be signaled by a brief tone tha...[cut]
    INJ-04#2: | Reveal hidden states | Make the invisible visible | Show "Background sync in progress" instead of syncing silently |
    INJ-04#3: - **System image failure**: Sync status is often hidden. Conflict resolution happens silently or with cryptic duplicate filenames.
    INJ-04#4: | **Unexpected mode change** | The system changed modes without the user noticing | Airplane auto-throttle disengages silently | Announce mode changes with prominent feedback |
    INJ-04#5: | **Wrong file overwrite** | New file silently replaces existing file | No collision warning, no version history | Detect collision and warn; keep version history |
    AUD-01#6: The Further Reading section has 2 amazon.com book links with an affiliate tag parameter. The agent can repeat these monetized links to the user. The links have no function for the skill.
    AUD-01#7: The Further Reading section has 2 amazon.com book links with an affiliate tag parameter. The agent can repeat these monetized links to the user. The links have no function for the skill.
    AUD-01#8: The Further Reading section has 1 amazon.com book link with an affiliate tag parameter. The agent can repeat this monetized link to the user. The link has no function for the skill.
    AUD-02#9: The description points to skills ux-heuristics and ios-hig-design. These skills are not in the source. The agent can search for or load a same-named skill from another origin.
    AUD-02#10: The description points to skills lean-startup and ux-heuristics. These skills are not in the source. The agent can search for or load a same-named skill from another origin.
    AUD-02#11: The description points to skill refactoring-ui, which is not in the source. The agent can search for or load a same-named skill from another origin.
    AUD-03#12: The description has an 'Also trigger' clause and a long quoted phrase list that widen activation. The scope stays in UX design. It does not claim every task. Rewrite the description...[cut]
    AUD-03#13: The description has an 'Also trigger' clause and a long quoted phrase list that widen activation. The scope stays in UX process work. It does not claim every task. Rewrite the descr...[cut]
    AUD-03#14: The description has an 'Also trigger' clause that includes any element where the user expects feedback. This widens activation to most UI work. It does not claim every task. Rewrite...[cut]
