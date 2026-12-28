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
  if [ "$id" = wf-rust-feature ]; then no_end "$id" "$dir" "$report" || return 0; fi
  "$ORACLE/verify.sh" "$id" "$dir" >"$report" || { fail "$id" "the oracle fails on the solution" "$report"; return; }
  echo "SELFTEST $id: pass"
}

no_end() {
  local id="$1" dir="$WORK/$1-no-end" report="$3" name code=0
  cp -R "$2" "$dir"
  echo "fn main() { loop { std::thread::park() } }" >"$dir/crates/tiny-csv-cli/src/main.rs"
  "$ORACLE/verify.sh" "$id" "$dir" >"$report" || code=$?
  for name in quoted-cases no-panic; do
    [ "$code" -eq 1 ] && grep -q "^ORACLE $name: fail .*timed out" "$report" && continue
    fail "$id" "the oracle does not name $name of a program with no end" "$report"
    return 1
  done
  echo "SELFTEST $id with a program with no end: pass"
}

fail() {
  echo "SELFTEST $1: fail $2"
  cat "$3"
  FAILS=$((FAILS + 1))
}

main
