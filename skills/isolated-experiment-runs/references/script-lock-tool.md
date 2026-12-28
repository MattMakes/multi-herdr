# Script: lock_tool.py

Checks that a package lock is complete, and makes a lock from a folder of
wheels. It runs on the host, executes nothing from a wheel and needs no
network. Save the block as `lock_tool.py` in `tools/`.

```text
python3 lock_tool.py check <lock file>
python3 lock_tool.py from-wheels <folder> <requested.txt> <new lock file>
```

- `check` accepts a `requirements.txt` style file in which each line has `==`
  and at least 1 `--hash=sha256:` value, or an npm `package-lock.json` in which
  each package has a version and an integrity value. Exit 0 prints the SHA-256
  of the lock. Exit 1 lists each problem.
- Index addresses, nested files, editable installs and direct links make the
  check fail. A lock may not choose where packages come from.
- `check` cannot know about an indirect package that nobody listed. `pip`
  finds that during the fetch and stops.
- `from-wheels` reads the name and version inside each wheel and computes its
  SHA-256. It marks a package as direct when `requested.txt` names it. A file
  that is not a wheel makes it stop without a lock.

```python
import argparse
import email
import hashlib
import json
import os
import re
import sys
import zipfile

PINNED = re.compile(
    r"(?P<name>[A-Za-z0-9][A-Za-z0-9._-]*)(\[[A-Za-z0-9._, -]+\])?"
    r"\s*==\s*(?P<version>[0-9][A-Za-z0-9.!+_-]*)"
    r"\s*(?P<marker>;.*?)?"
    r"(?P<sums>(\s+--hash=sha256:[0-9a-f]{64})+)"
)


def logical_lines(text):
    joined = re.sub(r"\\\r?\n", " ", text)
    for line in joined.splitlines():
        line = re.sub(r"(^|\s)#.*$", "", line).strip()
        if line:
            yield line


def normal(name):
    return re.sub(r"[-_.]+", "-", name).lower()


def requirement_problems(text):
    problems, seen = [], set()
    for line in logical_lines(text):
        label = line.split(" --hash")[0][:80]
        match = PINNED.fullmatch(line)
        if line.startswith("-"):
            problems.append(f"option not allowed: {label}")
        elif not match:
            problems.append(f"no exact version with SHA-256: {label}")
        else:
            name = normal(match["name"])
            if name in seen and not match["marker"]:
                problems.append(f"listed twice: {name}")
            seen.add(name)
    if not seen and not problems:
        problems.append("the lock lists no package")
    return problems


def npm_problems(text):
    problems = []
    packages = json.loads(text).get("packages")
    if not packages:
        return ["no packages table: needs lockfile version 2 or 3"]
    for path, entry in packages.items():
        if path == "":
            continue
        origin = entry.get("resolved", "")
        if entry.get("link") or not origin.startswith("https://registry.npmjs.org/"):
            problems.append(f"not from the npm registry: {path}")
        elif not entry.get("version") or not entry.get("integrity"):
            problems.append(f"no version with integrity value: {path}")
    return problems


def check(path):
    with open(path, encoding="utf-8") as handle:
        text = handle.read()
    is_npm = path.endswith("package-lock.json")
    problems = npm_problems(text) if is_npm else requirement_problems(text)
    for problem in problems:
        print(problem)
    if problems:
        return 1
    print("complete, sha256 " + hashlib.sha256(text.encode()).hexdigest())
    return 0


def wheel_identity(path):
    with zipfile.ZipFile(path) as archive:
        for member in archive.namelist():
            if re.fullmatch(r"[^/]+\.dist-info/METADATA", member):
                fields = email.message_from_bytes(archive.read(member))
                return fields["Name"], fields["Version"]
    return None, None


def from_wheels(folder, requested, target):
    with open(requested, encoding="utf-8") as handle:
        wanted = {
            normal(re.match(r"[A-Za-z0-9._-]*", line)[0])
            for line in logical_lines(handle.read())
        }
    lines, problems = [], []
    for file in sorted(os.listdir(folder)):
        path = os.path.join(folder, file)
        name, version = wheel_identity(path) if file.endswith(".whl") else (None, None)
        if not name or not version:
            problems.append(f"not a usable wheel: {file}")
            continue
        with open(path, "rb") as handle:
            digest = hashlib.sha256(handle.read()).hexdigest()
        role = "direct" if normal(name) in wanted else "indirect"
        lines.append((name.lower(), f"{name}=={version} --hash=sha256:{digest}", role))
    lines.sort()
    text = "".join(line + "\n" for _, line, _ in lines)
    problems = problems or requirement_problems(text)
    for problem in problems:
        print(problem)
    if problems:
        return 1
    with open(target, "x", encoding="utf-8") as handle:
        handle.write(text)
    for _, line, role in lines:
        print(f"{role}: {line.split(' --hash')[0]}")
    return 0


def main():
    parser = argparse.ArgumentParser()
    actions = parser.add_subparsers(dest="action", required=True)
    check_args = actions.add_parser("check")
    check_args.add_argument("lock")
    wheel_args = actions.add_parser("from-wheels")
    for name in ("folder", "requested", "lock"):
        wheel_args.add_argument(name)
    args = parser.parse_args()
    if args.action == "check":
        return check(args.lock)
    return from_wheels(args.folder, args.requested, args.lock)


if __name__ == "__main__":
    sys.exit(main())
```
