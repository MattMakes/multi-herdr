#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

seed_greenfield green-discovery wf-product-discovery "$1" "$2"
