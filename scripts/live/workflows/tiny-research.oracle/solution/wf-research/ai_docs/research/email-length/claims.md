# Check summary

Sources kept: 3. Claims removed: 0. Claims softened: 0. Checks not done: 0.

## Checks not done
none

## Claims
| Claim | Where | Sources | Result |
|---|---|---|---|
| C1: "the local part has 64 octets at most" | Limits | [1] | kept |
| C2: "the domain has 255 octets at most" | Limits | [1] | kept |
| C3: "the path has 256 octets at most" | Limits | [1] | kept |
| C4: "the whole address has 254 octets at most" | Limits | [1], [2] | kept |
| C5: "RFC 3696 gave 320 characters" | Conflicts and gaps | [2], [3] | kept |

## Links
| Source | Address | Claims | Result |
|---|---|---|---|
| [1] | https://www.rfc-editor.org/rfc/rfc5321 | C1, C2, C3, C4 | supports |
| [2] | https://www.rfc-editor.org/errata/eid1690 | C4, C5 | supports |
| [3] | https://www.rfc-editor.org/rfc/rfc3696 | C5 | supports |
