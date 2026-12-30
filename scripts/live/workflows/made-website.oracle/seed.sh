#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

[ "$1" = wf-improve-website ] || die "seed.sh: made-website has no workflow $1"
SNAPSHOT=$(snapshot_of wf-create-website 088) || exit 1
copy_tree "$SNAPSHOT" "$2"
copy_tree "$WORKFLOWS/made-website" "$2"
node "$WORKFLOWS/made-website.oracle/plant.mjs" "$2" || exit 1
seed_commit "$2" "Publish the website"
