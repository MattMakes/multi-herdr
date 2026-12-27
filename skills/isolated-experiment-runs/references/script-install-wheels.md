# Script: install_wheels.py

Unpacks fetched wheels into `/deps` with the Python standard library only. It
opens no connection. Use it inside an `install` container. Save the first block
as `install_wheels.py` in the `scripts/` folder of the experiment, and the
second as `test_install_wheels.py` beside it.

```text
python /scripts/install_wheels.py locked /lock/requirements.txt /downloads /deps
python /scripts/install_wheels.py source /downloads/<archive> <sha256> /deps
```

- `locked` compares every file in `/downloads` with the lock before it writes
  anything. An unlisted file, a wrong SHA-256 or an absent wheel ends it with
  exit 1. It executes nothing from a wheel.
- `source` checks a `.tar.gz` archive, calls the build program that the archive
  names, and unpacks the wheel that comes out. This executes the author's code.
  It needs Python 3.11.4 or later, and the build tools must be in `/deps`
  already.
- Commands of a package land in `/deps/bin`. Start one with
  `python /deps/bin/<command>`, or a compiled one by its path.
- When 2 packages contain the same path with different content, the later one
  wins and the script prints the path.
- It does not test whether a wheel suits the image. `pip download` chose the
  wheel for the image, so use the same digest in both steps.

```python
import argparse
import configparser
import hashlib
import importlib
import os
import re
import sys
import tarfile
import tempfile
import zipfile

SUM = re.compile(r"--hash=sha256:([0-9a-f]{64})")
SCHEMES = {
    "purelib": [],
    "platlib": [],
    "data": [],
    "scripts": ["bin"],
    "headers": ["include"],
}
SHEBANG = b"#!/usr/bin/env python"


class Refused(Exception):
    pass


def normal(name):
    return re.sub(r"[-_.]+", "-", name).lower()


def sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        while chunk := handle.read(1024 * 1024):
            digest.update(chunk)
    return digest.hexdigest()


def read_lock(path):
    with open(path, encoding="utf-8") as handle:
        text = re.sub(r"\\\r?\n", " ", handle.read())
    sums, required = {}, set()
    for line in text.splitlines():
        line = re.sub(r"(^|\s)#.*$", "", line).strip()
        if not line:
            continue
        match = re.match(r"([A-Za-z0-9][A-Za-z0-9._-]*)(\[[^\]]*\])?\s*==", line)
        if not match or not SUM.search(line):
            raise Refused(f"incomplete lock line: {line[:80]}")
        name = normal(match[1])
        sums.setdefault(name, set()).update(SUM.findall(line))
        if ";" not in line:
            required.add(name)
    return sums, required


def verified_wheels(lock, downloads):
    sums, required = read_lock(lock)
    wheels, found = [], set()
    for file in sorted(os.listdir(downloads)):
        path = os.path.join(downloads, file)
        name = normal(file.split("-")[0])
        if not file.endswith(".whl") or name not in sums:
            raise Refused(f"not a wheel from the lock: {file}")
        if sha256(path) not in sums[name]:
            raise Refused(f"checksum mismatch: {file}")
        wheels.append(path)
        found.add(name)
    if required - found:
        raise Refused("no wheel for: " + ", ".join(sorted(required - found)))
    return wheels


def destination(member):
    parts = member.split("/")
    if "\\" in member or any(part in ("", ".", "..") for part in parts):
        raise Refused(f"unsafe path in wheel: {member}")
    if not parts[0].endswith(".data"):
        return parts
    if len(parts) < 3 or parts[1] not in SCHEMES:
        raise Refused(f"unknown data folder in wheel: {member}")
    return SCHEMES[parts[1]] + parts[2:]


def save(deps, parts, body, executable):
    target = os.path.join(deps, *parts)
    os.makedirs(os.path.dirname(target), exist_ok=True)
    if os.path.exists(target):
        with open(target, "rb") as handle:
            if handle.read() != body:
                print("replaced: " + "/".join(parts))
    with open(target, "wb") as handle:
        handle.write(body)
    os.chmod(target, 0o755 if executable else 0o644)


def save_commands(deps, text):
    entries = configparser.ConfigParser(delimiters=("=",), interpolation=None)
    entries.optionxform = str
    entries.read_string(text)
    if not entries.has_section("console_scripts"):
        return
    for name, value in entries.items("console_scripts"):
        match = re.fullmatch(r"([\w.]+)\s*:\s*([\w.]+)\s*(\[.*\])?", value)
        if not match or not re.fullmatch(r"\w[\w.-]*", name):
            raise Refused(f"bad command entry: {name}")
        first = match[2].split(".")[0]
        body = f"import sys\nfrom {match[1]} import {first}\nsys.exit({match[2]}())\n"
        save(deps, ["bin", name], SHEBANG + b"\n" + body.encode(), True)


def unpack(wheel, deps):
    with zipfile.ZipFile(wheel) as archive:
        members = [item for item in archive.infolist() if not item.is_dir()]
        planned = [(item, destination(item.filename)) for item in members]
        for item, parts in planned:
            body = archive.read(item)
            is_script = ".data/scripts/" in item.filename
            if is_script and body.startswith(b"#!python"):
                body = SHEBANG + b"\n" + body.partition(b"\n")[2]
            save(deps, parts, body, is_script or bool(item.external_attr >> 16 & 0o111))
            if len(parts) == 2 and parts[0].endswith(".dist-info"):
                if parts[1] == "entry_points.txt":
                    save_commands(deps, body.decode())
    print("unpacked: " + os.path.basename(wheel))


def build(archive, work):
    import tomllib

    source, result = os.path.join(work, "source"), os.path.join(work, "wheel")
    os.mkdir(result)
    with tarfile.open(archive, "r:gz") as bundle:
        bundle.extractall(source, filter="data")
    top = os.listdir(source)
    if len(top) != 1:
        raise Refused("the archive must hold 1 top folder")
    os.chdir(os.path.join(source, top[0]))
    settings = {}
    if os.path.exists("pyproject.toml"):
        with open("pyproject.toml", "rb") as handle:
            settings = tomllib.load(handle).get("build-system", {})
    name = settings.get("build-backend", "setuptools.build_meta:__legacy__")
    sys.path[:0] = [os.path.abspath(path) for path in settings.get("backend-path", [])]
    module, _, attributes = name.partition(":")
    backend = importlib.import_module(module)
    for attribute in filter(None, attributes.split(".")):
        backend = getattr(backend, attribute)
    return os.path.join(result, backend.build_wheel(result))


def main():
    parser = argparse.ArgumentParser()
    actions = parser.add_subparsers(dest="action", required=True)
    locked = actions.add_parser("locked")
    for name in ("lock", "downloads", "deps"):
        locked.add_argument(name)
    source = actions.add_parser("source")
    for name in ("archive", "sha256", "deps"):
        source.add_argument(name)
    args = parser.parse_args()
    deps = os.path.abspath(args.deps)
    try:
        if args.action == "locked":
            for wheel in verified_wheels(args.lock, args.downloads):
                unpack(wheel, deps)
            return 0
        if sha256(args.archive) != args.sha256:
            raise Refused("checksum mismatch: " + os.path.basename(args.archive))
        archive, start = os.path.abspath(args.archive), os.getcwd()
        with tempfile.TemporaryDirectory() as work:
            unpack(build(archive, work), deps)
            os.chdir(start)
    except Refused as error:
        print(f"refused: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
```

```python
import hashlib
import io
import os
import subprocess
import sys
import tarfile
import tempfile
import unittest
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
TOOL = os.path.join(HERE, "install_wheels.py")
FILES = {
    "plant/__init__.py": "def main():\n    print('grown')\n",
    "plant-1.0.dist-info/METADATA": "Name: plant\nVersion: 1.0\n",
    "plant-1.0.dist-info/entry_points.txt": "[console_scripts]\ngrow = plant:main\n",
    "plant-1.0.data/purelib/extra.py": "x = 1\n",
    "plant-1.0.data/scripts/water": "#!python\nprint('wet')\n",
}
BACKEND = """
import zipfile
def build_wheel(folder, config_settings=None, metadata_directory=None):
    with zipfile.ZipFile(folder + "/seed-1.0-py3-none-any.whl", "w") as archive:
        archive.write("seed.py")
    return "seed-1.0-py3-none-any.whl"
"""
PROJECT = '[build-system]\nrequires = []\nbuild-backend = "maker"\nbackend-path = ["."]\n'


def digest(path):
    with open(path, "rb") as handle:
        return hashlib.sha256(handle.read()).hexdigest()


class InstallWheels(unittest.TestCase):
    def setUp(self):
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        self.root = holder.name
        self.downloads = self.path("downloads")
        self.deps = self.path("deps")
        os.mkdir(self.downloads)
        os.mkdir(self.deps)

    def path(self, *parts):
        return os.path.join(self.root, *parts)

    def wheel(self, files):
        path = os.path.join(self.downloads, "plant-1.0-py3-none-any.whl")
        with zipfile.ZipFile(path, "w") as archive:
            for name, text in files.items():
                archive.writestr(name, text)
        return digest(path)

    def tool(self, *args):
        return subprocess.run(
            [sys.executable, TOOL, *args], capture_output=True, text=True
        )

    def locked(self, text):
        lock = self.path("requirements.txt")
        with open(lock, "w", encoding="utf-8") as handle:
            handle.write(text)
        return self.tool("locked", lock, self.downloads, self.deps)

    def refuse(self, reason, result):
        self.assertEqual(result.returncode, 1, result.stdout)
        self.assertIn(reason, result.stderr)
        self.assertEqual(os.listdir(self.deps), [])

    def start(self, *args):
        env = {**os.environ, "PYTHONPATH": self.deps}
        result = subprocess.run(
            [sys.executable, *args], capture_output=True, text=True, env=env
        )
        return result.stdout.strip()

    def test_locked_wheel_can_be_imported_and_started(self):
        result = self.locked(f"Plant==1.0 \\\n    --hash=sha256:{self.wheel(FILES)}\n")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.start("-c", "import extra; print(extra.x)"), "1")
        self.assertEqual(self.start(os.path.join(self.deps, "bin", "grow")), "grown")
        water = os.path.join(self.deps, "bin", "water")
        self.assertEqual(self.start(water), "wet")
        self.assertTrue(os.access(water, os.X_OK))

    def test_wrong_sum_writes_nothing(self):
        self.wheel(FILES)
        self.refuse("checksum mismatch", self.locked(f"plant==1.0 --hash=sha256:{'0' * 64}\n"))

    def test_lock_and_downloads_must_agree(self):
        good = f"--hash=sha256:{self.wheel(FILES)}"
        self.refuse("no wheel for: soil", self.locked(f"plant==1.0 {good}\nsoil==2 {good}\n"))
        self.refuse("not a wheel from the lock", self.locked(f"soil==2 {good}\n"))
        self.refuse("incomplete lock line", self.locked("plant==1.0\n"))

    def test_package_for_another_platform_may_be_absent(self):
        good = f"--hash=sha256:{self.wheel(FILES)}"
        lock = f"plant==1.0 {good}\nsoil==2 ; sys_platform == 'win32' {good}\n"
        self.assertEqual(self.locked(lock).returncode, 0)

    def test_path_that_leaves_the_folder_is_refused(self):
        for name in ("../evil.py", "/evil.py", "plant-1.0.data/purelib/../../evil.py"):
            with self.subTest(name=name):
                value = self.wheel({"fine.py": "", name: "x"})
                self.refuse("unsafe path", self.locked(f"plant==1.0 --hash=sha256:{value}\n"))
                self.assertFalse(os.path.exists(self.path("evil.py")))

    def test_source_archive_is_checked_then_built(self):
        archive = self.path("seed-1.0.tar.gz")
        files = {"seed.py": "y = 2\n", "maker.py": BACKEND, "pyproject.toml": PROJECT}
        with tarfile.open(archive, "w:gz") as bundle:
            for name, text in files.items():
                item = tarfile.TarInfo("seed-1.0/" + name)
                item.size = len(text)
                item.mtime = 1_700_000_000
                bundle.addfile(item, io.BytesIO(text.encode()))
        self.refuse("checksum mismatch", self.tool("source", archive, "0" * 64, self.deps))
        result = self.tool("source", archive, digest(archive), self.deps)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.start("-c", "import seed; print(seed.y)"), "2")


if __name__ == "__main__":
    unittest.main()
```
