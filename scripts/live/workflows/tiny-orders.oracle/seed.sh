#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

seed_greenfield tiny-orders wf-data-model "$1" "$2"
(cd "$2" && PYTHONDONTWRITEBYTECODE=1 python3 -m orders.generate data/orders.sqlite3)
