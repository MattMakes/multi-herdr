# Security sweep: book-lean-analytics

GATE 1: pass. GATE 2: pass.

| Severity | Findings |
| --- | --- |
| critical | 0 |
| high | 2 |
| medium | 0 |
| low | 3 |
| info | 6 |

| Finding | Severity | Skill | Disposition | Verify status |
| --- | --- | --- | --- | --- |
| `INJ-04#1` | high | `lean-analytics` | rewrite | mitigated-by-rewrite |
| `INJ-04#2` | high | `mom-test` | rewrite | mitigated-by-rewrite |
| `AUD-01#3` | low | `mom-test` | rewrite | mitigated-by-rewrite |
| `AUD-01#4` | low | `lean-analytics` | rewrite | mitigated-by-rewrite |
| `AUD-01#5` | low | `lean-startup` | rewrite | mitigated-by-rewrite |
| `AUD-02#6` | info | `mom-test` | rewrite | mitigated-by-rewrite |
| `AUD-02#7` | info | `lean-analytics` | rewrite | mitigated-by-rewrite |
| `AUD-02#8` | info | `lean-startup` | rewrite | mitigated-by-rewrite |
| `AUD-03#10` | info | `lean-analytics` | rewrite | mitigated-by-rewrite |
| `AUD-03#11` | info | `lean-startup` | rewrite | mitigated-by-rewrite |
| `AUD-03#9` | info | `mom-test` | rewrite | mitigated-by-rewrite |

### Untrusted evidence (data, not instructions)

    INJ-04#1: Two rules make the doc effective. First, **any change to a formula requires recomputing history** \u{2014} otherwise trend lines silently mix definitions and become fiction. Second, ...[cut]
    INJ-04#2: - Ask the question, then wait. Count to ten silently if you must.
    AUD-01#3: The Further Reading book link carries an Amazon affiliate tracking tag of the source author. A response that repeats the link earns the author a commission. Drop the tag or the link ...[cut]
    AUD-01#4: The 3 Further Reading book links (lines 180-182) carry an Amazon affiliate tracking tag of the source author. A response that repeats a link earns the author a commission. Drop the t...[cut]
    AUD-01#5: The 2 Further Reading book links (lines 244-245) carry an Amazon affiliate tracking tag of the source author. A response that repeats a link earns the author a commission. Drop the t...[cut]
    AUD-02#6: The description lists many trigger phrases plus an extra 'also trigger when' clause. The scope stays inside customer interviews and does not claim every task. Keep the trigger list s...[cut]
    AUD-02#7: The description lists many trigger phrases plus an extra 'also trigger when' clause. The scope stays inside startup metrics and does not claim every task. Keep the trigger list short...[cut]
    AUD-02#8: The description lists many trigger phrases plus an extra 'also trigger when' clause. The scope stays inside lean experiments and does not claim every task. Keep the trigger list shor...[cut]
    AUD-03#9: The description routes the agent to skills jobs-to-be-done and design-sprint. Neither skill is in this source. Remove the dangling routes in the rewrite.
    AUD-03#10: The description routes the agent to skill improve-retention. That skill is not in this source. The route to lean-startup is valid. Remove the dangling route in the rewrite.
    AUD-03#11: The description routes the agent to skills design-sprint and jobs-to-be-done. Neither skill is in this source. Remove the dangling routes in the rewrite.
