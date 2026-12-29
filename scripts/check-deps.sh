#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
nfr=${HORCH_NFR_RS:-crates/horch-core/tests/nfr.rs}
allowed() {
  local list
  list=$(awk -v want="$1" -v var="$2" '
    /^fn / { f = $2; sub(/\(.*/, "", f) }
    f == want && $0 ~ "let " var " = \\[" { on = 1 }
    on {
      while (match($0, /"[^"]*"/)) { printf "%s ", substr($0, RSTART + 1, RLENGTH - 2); $0 = substr($0, RSTART + RLENGTH) }
      if ($0 ~ /\];/) exit
    }
  ' "$nfr")
  [ -n "$list" ] || { echo "NFR-05/06: no list '$2' in $1 of $nfr" >&2; exit 2; }
  echo "$list"
}
allowed_core=$(allowed nfr_05_no_new_runtime_crates allowed_core)
allowed_horch=$(allowed nfr_05_no_new_runtime_crates allowed)
allowed_marketplace=$(allowed nfr_06_dependency_allowlist allowed)
fail=0
check() {
  local crate=$1 allowed=$2
  local deps
  deps=$(cargo tree -p "$crate" -e normal --depth 1 --prefix none 2>/dev/null | tail -n +2 | awk '{print $1}' | sort -u)
  for d in $deps; do
    case " $allowed " in *" $d "*) ;; *) echo "NFR-05/06: $crate depends on '$d', which is not allowed"; fail=1 ;; esac
  done
}
check horch-core "$allowed_core"
check horch "$allowed_horch"
if cargo tree -p horch-marketplace --depth 0 >/dev/null 2>&1; then
  check horch-marketplace "$allowed_marketplace"
fi
targets=$(awk '$1 == "targets:" && $2 !~ /\$/ { gsub(/,/, " ", $2); print $2 }' .github/workflows/release.yml)
[ -n "$targets" ] || { echo "lock: no release target in .github/workflows/release.yml" >&2; exit 2; }
built=$(for t in $targets; do cargo tree --workspace --locked --target "$t" -e normal,build,dev --prefix none -f '{p}'; done |
  awk 'NF { print $1, substr($2, 2) }' | sort -u)
locked=$(awk -F'"' '/^name = / { n = $2 } /^version = "/ { print n " " $2 }' "${HORCH_CARGO_LOCK:-Cargo.lock}" | sort -u)
extra=$(comm -23 <(echo "$locked") <(echo "$built"))
if [ -n "$extra" ]; then
  sed "s/.*/lock: Cargo.lock holds '&', which no release target builds/" <<<"$extra"
  fail=1
fi
exit $fail
