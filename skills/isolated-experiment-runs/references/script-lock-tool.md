# Script: lock_tool.py

Checks that a package lock is complete, and makes a lock from a folder of
wheels. It runs on the host, executes nothing from a wheel and needs no
network. Save the first block as `lock_tool.py` in `tools/`, and the second as
`test_lock_tool.py` beside it.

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

```python
import json
import os
import subprocess
import sys
import tempfile
import unittest
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
TOOL = os.path.join(HERE, "lock_tool.py")
SUM = "a" * 64


class LockTool(unittest.TestCase):
    def setUp(self):
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        self.root = holder.name

    def save(self, name, text):
        path = os.path.join(self.root, name)
        with open(path, "w", encoding="utf-8") as handle:
            handle.write(text)
        return path

    def tool(self, *args):
        return subprocess.run(
            [sys.executable, TOOL, *args], capture_output=True, text=True
        )

    def check(self, text, name="requirements.txt"):
        return self.tool("check", self.save(name, text))

    def test_complete_lock_passes(self):
        text = (
            "# made by hand\n"
            f"numpy==1.26.4 \\\n    --hash=sha256:{SUM} \\\n    --hash=sha256:{SUM}\n"
            f"tomli==2.0.1 ; python_version < '3.11' --hash=sha256:{SUM}\n"
        )
        result = self.check(text)
        self.assertEqual(result.returncode, 0, result.stdout)
        self.assertIn("complete, sha256", result.stdout)

    def test_names_only_fail_one_by_one(self):
        result = self.check("numpy\npandas\nscipy\n")
        self.assertEqual(result.returncode, 1)
        for name in ("numpy", "pandas", "scipy"):
            self.assertIn(f"no exact version with SHA-256: {name}", result.stdout)

    def test_weak_entries_fail(self):
        for text in (
            "",
            "numpy==1.26.4\n",
            f"numpy>=1.26 --hash=sha256:{SUM}\n",
            f"numpy==1.* --hash=sha256:{SUM}\n",
            f"numpy @ https://example.org/n.whl --hash=sha256:{SUM}\n",
            f"-r other.txt\nnumpy==1.0 --hash=sha256:{SUM}\n",
            f"a-b==1 --hash=sha256:{SUM}\nA_b==2 --hash=sha256:{SUM}\n",
        ):
            with self.subTest(text=text):
                self.assertEqual(self.check(text).returncode, 1)

    def test_npm_lock_needs_integrity(self):
        entry = {
            "version": "1.0.0",
            "resolved": "https://registry.npmjs.org/a/-/a-1.0.0.tgz",
            "integrity": "sha512-abc",
        }
        lock = {"packages": {"": {}, "node_modules/a": entry}}
        good = self.check(json.dumps(lock), "package-lock.json")
        self.assertEqual(good.returncode, 0, good.stdout)
        del entry["integrity"]
        bad = self.check(json.dumps(lock), "package-lock.json")
        self.assertIn("node_modules/a", bad.stdout)
        self.assertEqual(bad.returncode, 1)

    def wheels(self):
        folder = os.path.join(self.root, "resolve")
        os.mkdir(folder)
        for name in ("zeta", "alpha"):
            path = os.path.join(folder, f"{name}-1.2-py3-none-any.whl")
            with zipfile.ZipFile(path, "w") as archive:
                metadata = f"Name: {name}\nVersion: 1.2\n"
                archive.writestr(f"{name}-1.2.dist-info/METADATA", metadata)
        return folder, self.save("requested.txt", "Zeta>=1\n")

    def test_wheels_become_a_lock_that_passes(self):
        lock = os.path.join(self.root, "new.txt")
        result = self.tool("from-wheels", *self.wheels(), lock)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("direct: zeta==1.2", result.stdout.splitlines())
        self.assertIn("indirect: alpha==1.2", result.stdout.splitlines())
        self.assertEqual(self.tool("check", lock).returncode, 0)

    def test_other_file_type_writes_no_lock(self):
        folder, requested = self.wheels()
        self.save("resolve/beta-1.2.tar.gz", "x")
        lock = os.path.join(self.root, "new.txt")
        result = self.tool("from-wheels", folder, requested, lock)
        self.assertEqual(result.returncode, 1)
        self.assertIn("not a usable wheel: beta-1.2.tar.gz", result.stdout)
        self.assertFalse(os.path.exists(lock))


if __name__ == "__main__":
    unittest.main()
```
