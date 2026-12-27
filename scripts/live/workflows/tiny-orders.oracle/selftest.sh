#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

selftest tiny-orders wf-data-model order-count address-columns rollback
