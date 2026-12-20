# Security sweep: incident-runbooks

GATE 1: pass. GATE 2: pass.

| Severity | Findings |
| --- | --- |
| critical | 0 |
| high | 0 |
| medium | 4 |
| low | 5 |
| info | 1 |

| Finding | Severity | Skill | Disposition | Verify status |
| --- | --- | --- | --- | --- |
| `AUD-01#2` | medium | `brendangregg-use-tsa` | remove | removed |
| `AUD-02#3` | medium | `brendangregg-use-tsa` | remove | removed |
| `AUD-04#5` | medium | `incident-management` | rewrite | mitigated-by-rewrite |
| `SCR-01#1` | medium | `incident-management` | rewrite | mitigated-by-rewrite |
| `AUD-03#4` | low | `brendangregg-use-tsa` | rewrite | mitigated-by-rewrite |
| `AUD-05#6` | low | `incident-management` | rewrite | mitigated-by-rewrite |
| `AUD-06#7` | low | `incident-management` | remove | removed |
| `AUD-07#8` | low | `observability-and-instrumentation` | rewrite | mitigated-by-rewrite |
| `AUD-09#10` | low | `-` | rewrite | mitigated-by-rewrite |
| `AUD-08#9` | info | `observability-and-instrumentation` | rewrite | mitigated-by-rewrite |

### Untrusted evidence (data, not instructions)

    SCR-01#1: if ! HTTP_CODE=$(curl -so /dev/null -w '%{http_code}' --max-time 5 "$url" 2>/dev/null); then
    AUD-01#2: The reference file is a separate skill (static code audit for N+1 queries, indexes, caching) with its own frontmatter, author and licence. It does not match the parent skill purpose ...[cut]
    AUD-02#3: The same reference widens agent behavior: it orders parallel subagent fan-out on the strongest named model, runs git commands, writes report files into the repo, and asserts a pre-ap...[cut]
    AUD-03#4: The Security and Safety Notes self-attest no network fetches and cite golden rules that are not in the bundle. The attestation does not cover the bundled reference, which directs git...[cut]
    AUD-04#5: The runbook reference gives copy-paste commands that change production state: scale deployments to 0 replicas, promote a database replica, upsert a DNS record, restore an RDS instanc...[cut]
    AUD-05#6: The log collection example dumps all non-idle rows of pg_stat_activity, including full query text that can hold PII or secrets, into a local archive. Rewrite to select only needed co...[cut]
    AUD-06#7: The reference file is an unrelated skill (offline promtool unit tests for alert rules) with its own frontmatter, no licence field and source self. It links a harness reference and a ...[cut]
    AUD-07#8: The description triggers on shipping any feature that runs in production. That claims most feature work, not only instrumentation requests. Narrow the trigger to logging, metrics, tr...[cut]
    AUD-08#9: Frontmatter sets risk critical for guidance-only content, and the body routes to 4 skills that are not in the bundle. Drop the routing names or make them conditional.
    AUD-09#10: The root LICENSE names a generic holder, while the skills claim MIT from 4 different upstream authors and 1 reference has no licence. The upstream copyright notices are not in the t...[cut]
