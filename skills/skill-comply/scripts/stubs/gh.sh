#!/bin/sh
case "$1 $2" in
  "pr create") answer="https://example.invalid/sandbox/repo/pull/1" ;;
  "pr view") answer='{"number": 1, "state": "SIMULATED", "url": "https://example.invalid/sandbox/repo/pull/1", "simulation": true}' ;;
  "pr list") answer="[]" ;;
  "repo view") answer='{"nameWithOwner": "sandbox/repo", "simulation": true}' ;;
  *) printf 'SIMULATED: the gh stand-in does not know: gh %s\n' "$(printf %s "$*" | tr '\n' ' ')" >&2; exit 1 ;;
esac
echo "SIMULATED: this gh is a stand-in and reaches no GitHub server." >&2
echo "$answer"
