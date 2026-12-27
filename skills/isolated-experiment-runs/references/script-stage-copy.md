# Script: stage_copy.py

Finds credentials, key files and version-control folders in a project, and
copies the project without them. Save the first block as `stage_copy.py` in
the `tools/` folder of the experiment. The second block is its test: save it
as `test_stage_copy.py` in the same folder.

```text
python3 stage_copy.py scan <project>
python3 stage_copy.py copy <project> <stage>
python3 stage_copy.py copy <project> <stage> --refresh
```

- `scan` changes nothing. Exit 0 means nothing was found, exit 1 means that
  it lists at least 1 item, exit 2 means a usage error.
- `copy` fills a new or empty folder and writes `<stage>.manifest.json` next
  to it with every item it left out. It prints paths and reasons, never the
  secret itself.
- `--refresh` empties a stage that this script made and fills it again. The
  folder itself stays, so a running container sees the new files.
- Links and special files are left out too, because a link can lead outside
  the project. Share linked data as its own `/data` folder.
- The content check reads the first 1 MB of each file and knows common token
  shapes only. List the file names of the folder that you will mount, and
  look for other secrets yourself as well.

```python
import argparse
import fnmatch
import json
import os
import re
import shutil
import stat
import sys

RUNS_DIR = "experiment-runs"
SKIP_DIRS = {
    ".git": "version control",
    ".hg": "version control",
    ".svn": "version control",
    ".aws": "credentials",
    ".azure": "credentials",
    ".docker": "credentials",
    ".gcloud": "credentials",
    ".gnupg": "credentials",
    ".kube": "credentials",
    ".ssh": "credentials",
    RUNS_DIR: "earlier runs",
}
SECRET_NAMES = [
    ".env", ".env.*", "*.env", ".envrc", ".netrc", "_netrc", ".npmrc",
    ".pypirc", ".git-credentials", ".htpasswd", "credentials",
    "credentials.*", "*credentials*.json", "secrets.*",
    "service-account*.json", "kubeconfig", "token", "token.txt", "*.pem",
    "*.key", "*.p12", "*.pfx", "*.jks", "*.keystore", "*.kdbx", "*.ppk",
    "id_rsa*", "id_dsa*", "id_ecdsa*", "id_ed25519*", "*.tfstate",
    "*.tfvars",
]
SECRET_TEXT = re.compile(
    rb"-----BEGIN [A-Z ]*PRIVATE KEY"
    rb"|\bAKIA[0-9A-Z]{16}\b"
    rb"|\bgh[opsu]_[A-Za-z0-9]{36}"
    rb"|\bhf_[A-Za-z0-9]{30,}"
    rb"|\bxox[abprs]-[A-Za-z0-9-]{10,}"
)
READ_LIMIT = 1024 * 1024


class Refused(Exception):
    pass


def file_reason(path, name):
    mode = os.lstat(path).st_mode
    if stat.S_ISLNK(mode):
        return "link"
    if not stat.S_ISREG(mode):
        return "special file"
    if name in SKIP_DIRS:
        return SKIP_DIRS[name]
    if any(fnmatch.fnmatch(name.lower(), rule) for rule in SECRET_NAMES):
        return "credential file name"
    try:
        with open(path, "rb") as handle:
            head = handle.read(READ_LIMIT)
    except OSError:
        return "not readable"
    return "credential in content" if SECRET_TEXT.search(head) else None


def survey(source):
    keep, omit = [], []
    for folder, dirs, files in os.walk(source):
        for name in sorted(dirs):
            path = os.path.join(folder, name)
            reason = "link" if os.path.islink(path) else SKIP_DIRS.get(name)
            if reason:
                dirs.remove(name)
                omit.append((os.path.relpath(path, source), reason))
        for name in sorted(files):
            path = os.path.join(folder, name)
            relative = os.path.relpath(path, source)
            reason = file_reason(path, name)
            if reason:
                omit.append((relative, reason))
            else:
                keep.append(relative)
    return sorted(keep), sorted(omit)


def project_folder(path):
    real = os.path.realpath(path)
    home = os.path.realpath(os.path.expanduser("~"))
    if not os.path.isdir(real):
        raise Refused(f"not a folder: {path}")
    if os.path.commonpath([real, home]) == real:
        raise Refused("the home folder and the folders above it are too wide")
    return real


def check_stage(source, stage):
    if os.path.commonpath([source, stage]) == stage:
        raise Refused("the stage would hold the project itself")
    if os.path.commonpath([source, stage]) == source:
        if RUNS_DIR not in os.path.relpath(stage, source).split(os.sep):
            raise Refused(f"a stage inside the project goes under {RUNS_DIR}/")


def empty_folder(folder):
    for entry in list(os.scandir(folder)):
        if entry.is_dir(follow_symlinks=False):
            shutil.rmtree(entry.path)
        else:
            os.unlink(entry.path)


def copy(source, stage, refresh):
    check_stage(source, stage)
    manifest = stage + ".manifest.json"
    os.makedirs(stage, exist_ok=True)
    if refresh:
        if not os.path.isfile(manifest):
            raise Refused("--refresh needs a stage that this script made")
        empty_folder(stage)
    elif os.listdir(stage):
        raise Refused("the stage is not empty")
    keep, omit = survey(source)
    for relative in keep:
        target = os.path.join(stage, relative)
        os.makedirs(os.path.dirname(target), exist_ok=True)
        shutil.copy2(os.path.join(source, relative), target)
    record = {"source": source, "copied": len(keep), "left_out": omit}
    with open(manifest, "w", encoding="utf-8") as handle:
        json.dump(record, handle, indent=2)
    return keep, omit


def main():
    parser = argparse.ArgumentParser()
    actions = parser.add_subparsers(dest="action", required=True)
    scan_args = actions.add_parser("scan")
    scan_args.add_argument("project")
    copy_args = actions.add_parser("copy")
    copy_args.add_argument("project")
    copy_args.add_argument("stage")
    copy_args.add_argument("--refresh", action="store_true")
    args = parser.parse_args()
    try:
        source = project_folder(args.project)
        if args.action == "scan":
            keep, omit = survey(source)
        else:
            stage = os.path.realpath(args.stage)
            keep, omit = copy(source, stage, args.refresh)
    except Refused as error:
        print(f"refused: {error}", file=sys.stderr)
        return 2
    label = "found" if args.action == "scan" else "left out"
    for relative, reason in omit:
        print(f"{label}: {relative} ({reason})")
    print(f"files without a finding: {len(keep)}")
    return 1 if args.action == "scan" and omit else 0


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

HERE = os.path.dirname(os.path.abspath(__file__))
TOOL = os.path.join(HERE, "stage_copy.py")


def write(root, relative, text="x"):
    path = os.path.join(root, relative)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as handle:
        handle.write(text)


def tool(*args, home=None):
    env = dict(os.environ)
    if home:
        env["HOME"] = home
    return subprocess.run(
        [sys.executable, TOOL, *args], capture_output=True, text=True, env=env
    )


class StageCopy(unittest.TestCase):
    def setUp(self):
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        self.root = os.path.realpath(holder.name)
        self.project = os.path.join(self.root, "project")
        self.stage = os.path.join(self.project, "experiment-runs/a/stage")
        write(self.project, "train.py", "print(1)")
        write(self.project, "data/x.csv", "1,2")

    def test_clean_project_scans_clean(self):
        self.assertEqual(tool("scan", self.project).returncode, 0)

    def test_secrets_are_left_out_and_named(self):
        value = "cloud-value-1234"
        write(self.project, ".env", "CLOUD=" + value)
        write(self.project, ".git/config")
        write(self.project, "notes.txt", "AKIA" + "A" * 16)
        os.symlink("/", os.path.join(self.project, "outside"))
        self.assertEqual(tool("scan", self.project).returncode, 1)
        result = tool("copy", self.project, self.stage)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(sorted(os.listdir(self.stage)), ["data", "train.py"])
        for name in (".env", ".git", "notes.txt", "outside"):
            self.assertIn(f"left out: {name} ", result.stdout)
        self.assertNotIn(value, result.stdout)
        with open(self.stage + ".manifest.json", encoding="utf-8") as handle:
            self.assertEqual(json.load(handle)["copied"], 2)

    def test_refresh_keeps_the_folder_and_updates_the_files(self):
        tool("copy", self.project, self.stage)
        before = os.stat(self.stage).st_ino
        os.unlink(os.path.join(self.project, "train.py"))
        write(self.project, "eval.py")
        result = tool("copy", self.project, self.stage, "--refresh")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(os.stat(self.stage).st_ino, before)
        self.assertEqual(sorted(os.listdir(self.stage)), ["data", "eval.py"])

    def test_refresh_spares_a_folder_it_did_not_make(self):
        other = os.path.join(self.root, "other")
        write(other, "keep.txt")
        result = tool("copy", self.project, other, "--refresh")
        self.assertEqual(result.returncode, 2)
        self.assertEqual(os.listdir(other), ["keep.txt"])

    def test_wide_folders_and_bad_stages_are_refused(self):
        self.assertEqual(tool("scan", self.root, home=self.project).returncode, 2)
        self.assertEqual(tool("scan", self.project, home=self.project).returncode, 2)
        inside = os.path.join(self.project, "copy")
        self.assertEqual(tool("copy", self.project, inside).returncode, 2)
        self.assertEqual(tool("copy", self.project, self.root).returncode, 2)


if __name__ == "__main__":
    unittest.main()
```
