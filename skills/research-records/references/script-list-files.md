# Script: list-files

A Python 3.10+ program that uses the standard library only. It opens files for
reading, prints 1 line for each file and writes nothing. `SKILL.md` shows how to
run it straight from this page.

It lists regular files, newest first. It does not follow a symbolic link, and it
skips names that start with a dot. The title is the first `# ` heading in the
first 64 KiB of a Markdown file, cut at 120 characters.

```python
import argparse
import datetime
import json
import os
import sys
from pathlib import Path

HEAD_BYTES = 65536
TITLE_MAX = 120


def refuse(error):
    raise error


def research_files(folder):
    for parent, names, files in os.walk(folder, onerror=refuse):
        names[:] = [name for name in names if not name.startswith(".")]
        for name in files:
            path = Path(parent, name)
            if not name.startswith(".") and path.is_file() and not path.is_symlink():
                yield path


def title(path):
    if path.suffix.lower() != ".md":
        return ""
    with path.open("rb") as file:
        head = file.read(HEAD_BYTES).decode("utf-8", errors="replace")
    for line in head.splitlines():
        if line.startswith("# "):
            return line[2:].strip()[:TITLE_MAX]
    return ""


def row(path, stat):
    date = datetime.datetime.fromtimestamp(stat.st_mtime).strftime("%Y-%m-%d %H:%M")
    name = os.fsencode(path).decode("utf-8", errors="backslashreplace")
    return f"{date}  {stat.st_size}  {json.dumps(name)}  {json.dumps(title(path))}"


def main():
    parser = argparse.ArgumentParser(allow_abbrev=False)
    parser.add_argument("--folder", default="ai_docs/research")
    parser.add_argument("--limit", type=int, default=50)
    args = parser.parse_args()
    if args.limit < 1:
        parser.error("--limit must be 1 or more")
    try:
        found = [(path, path.stat()) for path in research_files(args.folder)]
        found.sort(key=lambda item: (-item[1].st_mtime_ns, str(item[0])))
        for path, stat in found[: args.limit]:
            print(row(path, stat))
    except OSError as error:
        print(f"cannot read {error.filename!a}: {error.strerror}", file=sys.stderr)
        return 2
    print(f"{len(found)} files, {max(0, len(found) - args.limit)} not shown")
    return 0


if __name__ == "__main__":
    sys.exit(main())
```

## Tests

Save the program as `list_files.py` and this block as `test_list_files.py` in 1
temporary folder.

```python
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / "list_files.py"


class ListFilesTest(unittest.TestCase):
    def setUp(self):
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        self.root = Path(holder.name)

    def add(self, name, text, age):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        os.utime(path, (1_900_000_000 - age, 1_900_000_000 - age))
        return path

    def run_script(self, *args, folder="."):
        return subprocess.run(
            [sys.executable, "-I", str(SCRIPT), f"--folder={folder}", *args],
            cwd=self.root,
            capture_output=True,
            text=True,
        )

    def test_newest_first_with_size_and_title(self):
        self.add("tides/plan.md", "Date: x\n# Plan: tides\n", 50)
        self.add("bees/report.md", "# Bees\n# Second\n", 10)
        self.add("bees/data.csv", "# not a title\n", 90)
        done = self.run_script()
        self.assertEqual(done.returncode, 0, done.stderr)
        fields = [line.split("  ")[1:] for line in done.stdout.splitlines()[:3]]
        self.assertEqual(
            fields,
            [
                ["16", '"bees/report.md"', '"Bees"'],
                ["22", '"tides/plan.md"', '"Plan: tides"'],
                ["14", '"bees/data.csv"', '""'],
            ],
        )
        self.assertEqual(done.stdout.splitlines()[3], "3 files, 0 not shown")

    def test_control_characters_stay_on_one_escaped_line(self):
        self.add('a\nb"\x1b[2J.md', "# T\x1b[31m \u202etitle\n", 1)
        done = self.run_script()
        lines = done.stdout.splitlines()
        self.assertEqual(len(lines), 2, lines)
        self.assertIn(r'"a\nb\"\u001b[2J.md"', lines[0])
        self.assertIn(r'"T\u001b[31m \u202etitle"', lines[0])

    def test_limit_counts_the_rest(self):
        for age in range(3):
            self.add(f"{age}.md", "", age)
        lines = self.run_script("--limit=1").stdout.splitlines()
        self.assertEqual(len(lines), 2)
        self.assertIn('"0.md"', lines[0])
        self.assertEqual(lines[1], "3 files, 2 not shown")

    def test_links_and_hidden_files_are_left_out(self):
        target = self.add("real.md", "# Real\n", 1)
        self.add(".hidden/x.md", "", 1)
        self.add(".note.md", "", 1)
        (self.root / "link.md").symlink_to(target)
        lines = self.run_script().stdout.splitlines()
        self.assertEqual(lines[-1], "1 files, 0 not shown")

    def test_a_missing_folder_is_an_error_and_not_an_empty_list(self):
        done = self.run_script(folder="gone")
        self.assertEqual(done.returncode, 2)
        self.assertIn("gone", done.stderr)
        self.assertEqual(done.stdout, "")


if __name__ == "__main__":
    unittest.main()
```
