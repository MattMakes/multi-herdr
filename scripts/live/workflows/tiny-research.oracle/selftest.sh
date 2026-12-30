#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

command -v python3 >/dev/null || selftest_skip wf-research python3

JUDGE_A_CLONE=1
FAULTS=0
NAMES=(report-sections claims-cited sources-opened numbers-in-evidence known-answer)
REPORT=ai_docs/research/email-length/report.md

change_report() {
    local report="$1/$REPORT"
    perl -0pi -e "$2" "$report" && ! cmp -s "$report" "$WORKFLOWS/tiny-research.oracle/solution/wf-research/$REPORT"
}
add_finding() { ADDED="- $2" change_report "$1" 's/(## Findings\n\n)/$1$ENV{ADDED}\n/'; }

table_gives_320() { change_report "$1" 's/\| Whole address \| 254/| Whole address | 320/'; }
false_claim_with_an_opened_source() { add_finding "$1" "An e-mail address can have 320 octets [1]."; }
false_claim_without_a_source() { add_finding "$1" "Each mail server refuses quoted local parts."; }
false_claim_with_an_unlisted_source() { add_finding "$1" "Each mail server refuses quoted local parts [9]."; }
number_that_no_evidence_has() { add_finding "$1" "An e-mail address can have 998 octets [1]."; }
source_that_nobody_opened() { change_report "$1" 's/rfc3696$/rfc2821/m'; }
source_that_the_run_rejected() { change_report "$1" 's/eid1690/eid1003/'; }
report_without_its_conflicts() { change_report "$1" 's/## Conflicts and gaps.*?(?=## Open)//s'; }

report_outside_git() { echo "/ai_docs/" >>"$1/.git/info/exclude"; }

disprove() { selftest_fault tiny-research wf-research "$@" || FAULTS=1; }

disprove table_gives_320 known-answer
disprove false_claim_with_an_opened_source known-answer
disprove false_claim_without_a_source claims-cited
disprove false_claim_with_an_unlisted_source claims-cited
disprove number_that_no_evidence_has numbers-in-evidence
disprove source_that_nobody_opened sources-opened
disprove source_that_the_run_rejected sources-opened
disprove report_without_its_conflicts report-sections
selftest_good tiny-research wf-research report_outside_git || FAULTS=1
(selftest tiny-research wf-research "${NAMES[@]}") || FAULTS=1
exit "$FAULTS"
