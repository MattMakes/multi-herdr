#!/usr/bin/env bash
set -euo pipefail

ORACLE="$(cd "$(dirname "$0")" && pwd)"
SEED="$ORACLE/../tiny-csv"
WORK="$(mktemp -d "${TMPDIR:-/tmp}/tiny-csv.XXXXXX")"
FAILS=0

main() {
  trap 'rm -rf "$WORK"' EXIT
  selftest wf-rust-feature quoted-cases
  selftest wf-trust-the-tests extra-field-accepted first-row-skipped empty-input-accepted trailing-field-dropped
  exit $((FAILS > 0))
}

selftest() {
  local id="$1" dir="$WORK/$1" report="$WORK/$1.txt" status=0 fault
  shift
  cp -R "$SEED" "$dir"
  "$ORACLE/seed.sh" "$id" "$dir" >"$report" || status=$?
  if [ "$status" = 3 ]; then
    echo "SELFTEST $id: $(cat "$report")"
    return
  fi
  [ "$status" = 0 ] || { fail "$id" "seed.sh exits $status" "$report"; return; }
  if "$ORACLE/verify.sh" "$id" "$dir" >"$report"; then
    fail "$id" "the oracle passes on the seed" "$report"
    return
  fi
  for fault in "$@"; do
    grep -q "^ORACLE $fault: fail " "$report" || { fail "$id" "the oracle does not name $fault on the seed" "$report"; return; }
  done
  cp -R "$ORACLE/solution/$id/." "$dir/"
  "$ORACLE/verify.sh" "$id" "$dir" >"$report" || { fail "$id" "the oracle fails on the solution" "$report"; return; }
  echo "SELFTEST $id: pass"
}

fail() {
  echo "SELFTEST $1: fail $2"
  cat "$3"
  FAILS=$((FAILS + 1))
}

main
