# Script: kept change

Run this when the loop ends. It writes the difference between the restore point
and the kept files to `experiments/best.patch`, and puts the project files back to
the restore point. Save the block as `kept-change.sh` in your scratch folder.

```text
sh kept-change.sh <top folder of the checkout> <experiments folder>
  [<file that the loop created> ...]
```

The first folder is the checkout whose files you edited. The script takes the list
of edited files from `restore/original/`. Name only files that the loop created
and that still exist, relative to the top folder: the script deletes them after it
saved them.

| Output | Exit code | Meaning |
|---|---|---|
| `status=saved patch=<path>` | 0 | The patch exists, and the project is at the restore point |
| `status=nothing-kept` | 0 | The project was at the restore point already. An older patch stays as it is |
| `refused: <reason>` | 2 | Nothing in the project changed |
| `failed: <reason>` | 1 | Copies of the kept files are in `restore/kept/`. Report it |

`git apply <patch>` in the top folder of the checkout puts the kept change back.

```sh
#!/bin/sh
set -eu

stop() {
  echo "$2: $3" >&2
  exit "$1"
}

present() {
  [ -e "$1" ] || [ -L "$1" ]
}

copy() {
  mkdir -p "$(dirname "$3/$1")"
  cp -pP "$2/$1" "$3/$1"
}

files_of() {
  (cd "$1" && find . ! -type d | sed 's|^\./||')
}

check_created() {
  case "/$1/" in
    //* | */../*) stop 2 refused "$1 is not a path inside the project" ;;
  esac
  if present "$original/$1"; then
    stop 2 refused "$1 is in restore/original, so the loop did not create it"
  fi
  if git -C "$project" ls-files --error-unmatch -- "$1" >/dev/null 2>&1; then
    stop 2 refused "$1 is in git, so the loop did not create it"
  fi
}

project=$(cd "$1" && pwd -P)
experiments=$(cd "$2" && pwd -P)
shift 2
original=$experiments/restore/original
kept=$experiments/restore/kept
patch=$experiments/best.patch

[ -d "$original" ] || stop 2 refused "$original is absent"
if [ -n "$(git -C "$project" rev-parse --show-prefix 2>/dev/null)" ]; then
  stop 2 refused "$project is not the top folder of the checkout"
fi
for file in "$@"; do
  check_created "$file"
done

rm -rf "$kept"
mkdir "$kept"
{ files_of "$original"; [ "$#" -eq 0 ] || printf '%s\n' "$@"; } | while IFS= read -r file; do
  if present "$project/$file"; then
    copy "$file" "$project" "$kept"
  fi
done

cd "$experiments/restore"
code=0
git diff --no-index --binary --no-prefix --no-renames --no-ext-diff --no-textconv \
  --no-color original kept >new.patch || code=$?
if [ "$code" -eq 0 ]; then
  rm new.patch
  echo "status=nothing-kept"
  exit 0
fi
[ "$code" -eq 1 ] || stop 2 refused "git diff ended with exit code $code"
mv new.patch "$patch"

files_of "$original" | while IFS= read -r file; do
  copy "$file" "$original" "$project"
done
for file in "$@"; do
  rm -f "$project/$file"
done
cd "$project"
git apply --check --whitespace=nowarn "$patch" || stop 1 failed "$patch does not apply"
echo "status=saved patch=$patch"
```
