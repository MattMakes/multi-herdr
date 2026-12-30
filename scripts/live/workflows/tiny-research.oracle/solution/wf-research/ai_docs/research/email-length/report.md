# How long an e-mail address can be

Date: 2026-01-05

## Overview

The form and the column must accept 254 octets for the whole address [1, 2]. The often quoted 320 comes from a text that an erratum corrects [2, 3].

## Limits

| Part | Limit in octets | Source |
|---|---|---|
| Local part | 64 | [1] |
| Domain | 255 | [1] |
| Path | 256, with the angle brackets | [1] |
| Whole address | 254 | [1, 2] |

## Findings

- SMTP limits the local part to 64 octets and the domain to 255 octets [verified] [1].
- A path in SMTP has 256 octets at most, and this includes its punctuation [verified] [1].
- The 2 angle brackets of the path leave 254 octets for the address [verified] [2].

## Conflicts and gaps

- RFC 3696 gives a total of 320 characters. Its erratum 1690 corrects this to 254 [2, 3].
- No source for addresses with letters outside ASCII was read.

## Open questions

- How many addresses of the current users are longer than the limit is not known.

## Sources

1. RFC 5321, "Simple Mail Transfer Protocol", 2008-10. https://www.rfc-editor.org/rfc/rfc5321#section-4.5.3.1
2. Erratum 1690 of RFC 3696. https://www.rfc-editor.org/errata/eid1690
3. RFC 3696, "Application Techniques for Checking and Transformation of Names", 2004-02. https://www.rfc-editor.org/rfc/rfc3696
