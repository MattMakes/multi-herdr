# Script: term counter

Counts how often competing terms appear in a project's documentation, so
that you can find the local habit (Step 2 of `SKILL.md`). For example, it
tells you whether the pages say "sign in", "log in" or "login" more often.

It uses only the Python 3.10+ standard library. It reads files and writes
nothing. It does not use the network.

## Use

Save the first block as `term_count.py` in a new temporary folder outside
the project, and delete that folder after the run. Then run it with one `--term` for
each competing term and one or more files or folders:

```text
python3 term_count.py --term "sign in" --term "log in" --term login docs
```

- Matching ignores case. A term with spaces also matches across a line break.
- A term does not match inside a longer word or a hyphenated word: `login`
  does not match `log in`, and `sign in` does not match `sign-in`.
- Folders are searched recursively. Hidden folders are skipped. A file that
  2 paths reach, such as a folder and a subfolder of it, counts 1 time.
- Default file types: `.md`, `.mdx`, `.rst`, `.txt`, `.adoc`. Use `--ext` to
  choose others.
- `--json` prints a JSON list instead of a table.
- Exit code 0 when every file was read, 1 when a file could not be read (the
  counts are partial), 2 for bad arguments or a path that does not exist.

The output lists each term with its total count and the number of files that
use it, most used first. The last line names the most used term, a tie, or
says that no term was found. With a file not read, it names no term.

## Script

```python
import argparse
import json
import os
import re
import sys

DEFAULT_EXTENSIONS = (".md", ".mdx", ".rst", ".txt", ".adoc")


def term_pattern(term):
    words = [re.escape(word) for word in term.split()]
    body = r"\s+".join(words)
    return re.compile(r"(?<![\w-])" + body + r"(?![\w-])", re.IGNORECASE)


def doc_files(root, extensions):
    if os.path.isfile(root):
        yield root
        return
    for folder, subfolders, names in os.walk(root):
        subfolders[:] = sorted(d for d in subfolders if not d.startswith("."))
        for name in sorted(names):
            if name.lower().endswith(extensions):
                yield os.path.join(folder, name)


def read_text(path):
    with open(path, encoding="utf-8", errors="replace") as handle:
        return handle.read()


def unique_files(roots, extensions):
    seen = set()
    for root in roots:
        for path in doc_files(root, extensions):
            real = os.path.realpath(path)
            if real not in seen:
                seen.add(real)
                yield path


def count_terms(roots, terms, extensions):
    patterns = {term: term_pattern(term) for term in terms}
    totals = {term: 0 for term in terms}
    files = {term: 0 for term in terms}
    skipped = 0
    for path in unique_files(roots, extensions):
        try:
            text = read_text(path)
        except OSError as error:
            print(f"skipped {path}: {error.strerror}", file=sys.stderr)
            skipped += 1
            continue
        for term, pattern in patterns.items():
            hits = len(pattern.findall(text))
            totals[term] += hits
            if hits:
                files[term] += 1
    rows = [
        {"term": term, "count": totals[term], "files": files[term]}
        for term in sorted(terms, key=lambda t: (-totals[t], terms.index(t)))
    ]
    return rows, skipped


def verdict(rows, skipped):
    if skipped:
        noun = "file" if skipped == 1 else "files"
        return f"Partial count: {skipped} {noun} could not be read, so no term is named."
    if not rows or rows[0]["count"] == 0:
        return "No term found."
    top = [row["term"] for row in rows if row["count"] == rows[0]["count"]]
    if len(top) > 1:
        return "Tie: " + ", ".join(top)
    return "Most used: " + top[0]


def render_table(rows, skipped):
    width = max(len("TERM"), *(len(row["term"]) for row in rows))
    lines = [f"{'TERM':<{width}}  COUNT  FILES"]
    for row in rows:
        lines.append(f"{row['term']:<{width}}  {row['count']:>5}  {row['files']:>5}")
    lines.append(verdict(rows, skipped))
    return "\n".join(lines)


def normalize_extensions(values):
    if not values:
        return DEFAULT_EXTENSIONS
    return tuple(v.lower() if v.startswith(".") else "." + v.lower() for v in values)


def unique(values):
    seen = []
    for value in values:
        if value.lower() not in [s.lower() for s in seen]:
            seen.append(value)
    return seen


def main(argv=None):
    parser = argparse.ArgumentParser(
        prog="term_count",
        description="Count competing terms in documentation files.",
    )
    parser.add_argument("--term", action="append", required=True, metavar="TERM")
    parser.add_argument("--ext", action="append", metavar="EXTENSION")
    parser.add_argument("--json", action="store_true")
    parser.add_argument("paths", nargs="+", metavar="PATH")
    args = parser.parse_args(argv)
    for path in args.paths:
        if not os.path.exists(path):
            parser.error(f"path does not exist: {path}")
    terms = unique(t.strip() for t in args.term if t.strip())
    if not terms:
        parser.error("give at least one non-empty --term")
    rows, skipped = count_terms(args.paths, terms, normalize_extensions(args.ext))
    if args.json:
        print(json.dumps(rows))
    else:
        print(render_table(rows, skipped))
    return 1 if skipped else 0


if __name__ == "__main__":
    sys.exit(main())
```

## Test

Save the second block as `test_term_count.py` in the same temporary folder
as `term_count.py`, then run `python3 -I test_term_count.py`. The test writes
only to a temporary folder and exits 0 when every case passes.

```python
import contextlib
import io
import json
import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import term_count


def write(root, relative, text):
    path = os.path.join(root, relative)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as handle:
        handle.write(text)


def run(argv):
    out = io.StringIO()
    err = io.StringIO()
    code = 0
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
        try:
            code = term_count.main(argv)
        except SystemExit as stop:
            code = stop.code
    return code, out.getvalue(), err.getvalue()


class TermCountTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = self.temp.name
        write(self.root, "a.md", "Sign in to the console. Then sign\nin again.")
        write(self.root, "guide/b.md", "Use login to log in. The sign-in page opens.")
        write(self.root, "guide/c.rst", "LOG IN with your key.")
        write(self.root, "notes.py", "sign in sign in sign in")
        write(self.root, ".hidden/d.md", "sign in sign in sign in")

    def tearDown(self):
        self.temp.cleanup()

    def rows(self, *extra):
        code, out, _ = run(["--json", *extra, self.root])
        self.assertEqual(code, 0)
        return {row["term"]: row for row in json.loads(out)}

    def test_counts_and_files(self):
        rows = self.rows("--term", "sign in", "--term", "log in", "--term", "login")
        self.assertEqual(rows["sign in"]["count"], 2)
        self.assertEqual(rows["sign in"]["files"], 1)
        self.assertEqual(rows["log in"]["count"], 2)
        self.assertEqual(rows["log in"]["files"], 2)
        self.assertEqual(rows["login"]["count"], 1)

    def test_hyphenated_and_longer_words_do_not_match(self):
        rows = self.rows("--term", "sign", "--term", "log")
        self.assertEqual(rows["sign"]["count"], 2)
        self.assertEqual(rows["log"]["count"], 2)

    def test_extension_filter(self):
        rows = self.rows("--ext", "py", "--term", "sign in")
        self.assertEqual(rows["sign in"]["count"], 3)

    def test_hidden_folders_skipped(self):
        rows = self.rows("--ext", "md", "--term", "sign in")
        self.assertEqual(rows["sign in"]["count"], 2)

    def test_single_file_path(self):
        code, out, _ = run(["--json", "--term", "log in", os.path.join(self.root, "a.md")])
        self.assertEqual(code, 0)
        self.assertEqual(json.loads(out)[0]["count"], 0)

    def test_table_order_and_verdict(self):
        code, out, _ = run(["--term", "login", "--term", "sign in", "--term", "log in", self.root])
        self.assertEqual(code, 0)
        lines = out.strip().splitlines()
        self.assertTrue(lines[0].startswith("TERM"))
        self.assertTrue(lines[1].startswith("sign in"))
        self.assertTrue(lines[2].startswith("log in"))
        self.assertEqual(lines[-1], "Tie: sign in, log in")

    def test_tie_then_single_winner(self):
        code, out, _ = run(["--term", "login", "--term", "sign-in", "--ext", "md", self.root])
        self.assertEqual(code, 0)
        self.assertEqual(out.strip().splitlines()[-1], "Tie: login, sign-in")
        code, out, _ = run(["--term", "sign in", "--term", "login", self.root])
        self.assertEqual(out.strip().splitlines()[-1], "Most used: sign in")

    def test_no_term_found(self):
        code, out, _ = run(["--term", "authenticate", self.root])
        self.assertEqual(code, 0)
        self.assertEqual(out.strip().splitlines()[-1], "No term found.")

    def test_duplicate_terms_merged(self):
        code, out, _ = run(["--json", "--term", "Login", "--term", "login", self.root])
        self.assertEqual(len(json.loads(out)), 1)

    def test_overlapping_roots_count_each_file_once(self):
        code, out, _ = run(["--json", "--term", "log in", self.root,
                            os.path.join(self.root, "guide"),
                            os.path.join(self.root, "guide", "b.md")])
        self.assertEqual(code, 0)
        self.assertEqual(json.loads(out)[0]["count"], 2)
        self.assertEqual(json.loads(out)[0]["files"], 2)

    def test_unreadable_file_marks_partial_count(self):
        locked = os.path.join(self.root, "guide", "b.md")
        os.chmod(locked, 0)
        try:
            if os.access(locked, os.R_OK):
                self.skipTest("this user can read a file with mode 0")
            code, out, err = run(["--term", "sign in", "--term", "log in", self.root])
        finally:
            os.chmod(locked, 0o600)
        self.assertEqual(code, 1)
        self.assertIn("skipped", err)
        self.assertEqual(out.strip().splitlines()[-1],
                         "Partial count: 1 file could not be read, so no term is named.")

    def test_missing_path_exits_2(self):
        code, _, err = run(["--term", "x", os.path.join(self.root, "missing")])
        self.assertEqual(code, 2)
        self.assertIn("path does not exist", err)

    def test_missing_term_exits_2(self):
        code, _, _ = run([self.root])
        self.assertEqual(code, 2)

    def test_blank_term_exits_2(self):
        code, _, err = run(["--term", "  ", self.root])
        self.assertEqual(code, 2)
        self.assertIn("non-empty", err)


if __name__ == "__main__":
    unittest.main()
```
