#!/bin/sh
set -eu

REPO="https://github.com/MattMakes/skill-marketplace"
COMMIT="17be4c648d4d9b435872be18dc7d2cb216ffa256"
SKILL="plugins/software/skills/complexity-sweep"

out=${1:?usage: build-analyser.sh <out-dir>}
mkdir -p "$out"
out=$(cd "$out" && pwd)

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT HUP INT TERM

git init -q "$work/src"
git -C "$work/src" fetch -q --depth 1 "$REPO" "$COMMIT"
git -C "$work/src" checkout -q FETCH_HEAD

code="$work/src/$SKILL/code"
(cd "$code/core" && npm ci --silent && npm run --silent build)
(cd "$code/cli" && npm ci --silent && npm run --silent build)

stage="$work/stage/complexity-sweep"
mkdir -p "$stage/code/cli/dist" "$stage/code/grammars"
(cd "$code/cli" && ./node_modules/.bin/esbuild dist/index.js \
  --bundle --platform=node --format=cjs --log-level=warning \
  --legal-comments=inline --outfile="$stage/code/cli/dist/index.js")
cp "$code/core/node_modules/web-tree-sitter/web-tree-sitter.wasm" "$stage/code/cli/dist/"
cp "$code/core/node_modules/web-tree-sitter/LICENSE" "$stage/code/cli/dist/LICENSE-web-tree-sitter"
cp "$code/core/grammars/"* "$stage/code/grammars/"
printf '%s %s\n' "$REPO" "$COMMIT" > "$stage/SOURCE"

rm -f "$out/complexity-sweep.tar.gz" "$out/complexity-sweep.zip"
tar -czf "$out/complexity-sweep.tar.gz" -C "$work/stage" complexity-sweep
(cd "$work/stage" && zip -q -r "$out/complexity-sweep.zip" complexity-sweep)

echo "$out/complexity-sweep.tar.gz"
echo "$out/complexity-sweep.zip"
