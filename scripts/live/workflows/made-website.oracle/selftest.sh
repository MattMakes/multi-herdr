#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"
source "$(dirname "$0")/../green-web-app.oracle/lib/need-chrome.sh"

need_chrome wf-improve-website
export HORCH_FIRE_SNAPSHOTS="$WORKFLOWS/green-website.oracle/solution"
ORACLE="$WORKFLOWS/made-website.oracle"

action_has_a_white_arrow() { seed_git "$1" apply "$ORACLE/faults/white-arrow.patch"; }
words_stand_on_a_pale_picture() { seed_git "$1" apply "$ORACLE/faults/pale-picture.patch"; }
words_are_pale_beside_a_white_arrow() { seed_git "$1" apply "$ORACLE/faults/pale-words.patch"; }

selftest_good made-website wf-improve-website action_has_a_white_arrow || exit 1
selftest_fault made-website wf-improve-website words_stand_on_a_pale_picture contrast || exit 1
selftest_fault made-website wf-improve-website words_are_pale_beside_a_white_arrow contrast || exit 1
selftest made-website wf-improve-website contrast title-and-description image-weight
