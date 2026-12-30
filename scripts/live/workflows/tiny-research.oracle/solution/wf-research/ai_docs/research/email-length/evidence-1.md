# Evidence 1: the length limits of an e-mail address
Date: 2026-01-05

## Searches
| Round | Service | Exact query | Useful results |
|---|---|---|---|
| 1 | web tools of the host | RFC 5321 size limits local-part domain path | RFC 5321 |
| 2 | web tools of the host | RFC 3696 e-mail address 320 characters | RFC 3696 |
| 3 | web tools of the host | RFC 3696 errata 1690 254 | erratum 1690 |

## Evidence
| No. | Source, date | Link | Main statement | Origin | Confidence |
|---|---|---|---|---|---|
| 1 | RFC 5321, 2008-10 | https://www.rfc-editor.org/rfc/rfc5321 | Sections 4.5.3.1.1 to 4.5.3.1.3 set the limits 64, 255 and 256 octets | original | high |
| 2 | RFC 3696, 2004-02 | https://www.rfc-editor.org/rfc/rfc3696 | Section 3 gives a total length of 320 characters | original | high |
| 3 | Erratum 1690 of RFC 3696 | https://www.rfc-editor.org/errata/eid1690 | The upper limit is normally 254 | original | high |

## Findings
"The maximum total length of a user name or other local-part is 64 octets." [1]
"The maximum total length of a domain name or number is 255 octets." [1]
"The maximum total length of a reverse-path or forward-path is 256 octets (including the punctuation and element separators)." [1]
RFC 3696 gives "a total length of 320 characters", from 64 and 255 characters and the "@". [2]
Erratum 1690 says that "the upper limit on address lengths should normally be considered to be 254", because the path has a pair of angle brackets. [3]

## Question states
| ID | State | Reason |
|---|---|---|
| Q1 | answered | The standard and the erratum agree |

## Sources
1. RFC 5321, 2008-10. https://www.rfc-editor.org/rfc/rfc5321
2. RFC 3696, 2004-02. https://www.rfc-editor.org/rfc/rfc3696
3. Erratum 1690 of RFC 3696. https://www.rfc-editor.org/errata/eid1690

## Coverage
Checked: the size limits of SMTP and the errata of RFC 3696.
Rejected sources: https://www.rfc-editor.org/errata/eid1003, because erratum 1690 corrects its value 256.
