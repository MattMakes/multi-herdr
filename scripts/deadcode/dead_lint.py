#!/usr/bin/env python3
"""Find dead code in the places the compiler cannot judge.

clippy with -D warnings already rejects a private item nothing uses. Dead
code survives where rustc does not look: a `pub` item of a library crate,
an item under `allow(dead_code)`, a script definition, a fixture, a test
file no suite runs. This check reads the tracked files as text and fails on
each of those. It works on names: a name that appears nowhere but in its
own definition is dead.

    dead_lint.py check     fail on a finding that keep.json does not name
    dead_lint.py list      print every finding, kept or not

`keep.json` lists what stays on purpose, 1 entry per item, each with a
reason. The name `*` keeps every finding of that rule in that file. An entry
that matches no finding is itself a failure, so the list cannot outlive its
reasons.

Files copied from elsewhere (`copied_files` in skills/copied.json) are not
read as definitions: they stay as their source wrote them.
"""

from __future__ import annotations

import argparse
import ast
import contextlib
import json
import re
import subprocess
import sys
from collections import Counter
from dataclasses import dataclass
from pathlib import Path, PurePosixPath

from rust_uses import Item, Source, Uses

ROOT = Path(__file__).resolve().parents[2]
KEEP = Path(__file__).resolve().parent / "keep.json"
RUNNER = "scripts/script-tests.sh"
RUNNER_FIND = re.compile(r"\bfind ([\w./\-]+) -name '([^']+)'")
RUNNER_PATH = re.compile(r"[\w.\-]+(?:/[\w.\-]+)+(?![\w.\-]|/\$)")
UNREAD = ("scripts/deadcode/tests/", "scripts/deadcode/keep.json")
SEED_PROJECT = re.compile(r"scripts/live/workflows/[^/.]+/")

TEST_CRATES = ("crates/horch-e2e/",)
CALLED_BY_NAME = {"main", "serialize", "deserialize"}
WORD = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")
RUST_SKIP = re.compile(
    r"""//[^\n]*|/\*.*?\*/|b?r(\#*)".*?"\1|b?"(?:\\.|[^"\\])*"|b?'(?:\\[^']+|[^'\\])'""",
    re.S,
)
RUST_ITEM = re.compile(
    r"""^[ \t]*(?P<vis>pub(?:\([^)]*\))?[ \t]+)?
        (?:(?:const|async|unsafe|default)[ \t]+|extern[ \t]+(?:\S+[ \t]+)?)*
        (?P<kind>fn|struct|enum|trait|type|union|const|static)[ \t]+(?:mut[ \t]+)?
        (?P<name>[A-Za-z_][A-Za-z0-9_]*)""",
    re.M | re.X,
)
CFG_TEST = re.compile(r"#\[cfg\((?:test|all\(test|any\(test)[^\]]*\]")
TEST_MOD = re.compile(r"\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?mod\s+([a-z_0-9]+)\s*;")
BLANKET = re.compile(r"^#!\[allow\([^)]*\bdead_code\b", re.M)
SUPPRESSION = re.compile(r"#!?\[[^\]\n]*\ballow\([^)\n]*\b(?:dead_code|unused\w*)\b[^\]\n]*\]")
IMPL_LINE = re.compile(r"^[ \t]*(?:unsafe[ \t]+)?impl\b[^\n]*", re.M)

PY_DISPATCH = ("visit_", "do_", "on_", "op_", "handle_", "pytest_")
PY_HOOKS = {"main", "setUp", "tearDown", "setUpClass", "tearDownClass", "setUpModule", "tearDownModule"}
GD_FUNC = re.compile(r"^(?:static[ \t]+)?func[ \t]+([A-Za-z_][A-Za-z0-9_]*)", re.M)
JS_DEF = re.compile(
    r"^(?:export[ \t]+)?(?:async[ \t]+)?function[ \t]*\*?[ \t]*([A-Za-z_$][\w$]*)"
    r"|^export[ \t]+(?:const|let|class)[ \t]+([A-Za-z_$][\w$]*)",
    re.M,
)
TEST_FILE = re.compile(r"(?:^|/)(?:test_[^/]*\.py|[^/]*_test\.py|[^/]*\.test\.m?js)$")
TEXT_SUFFIXES = {
    "", ".rs", ".py", ".gd", ".js", ".mjs", ".sh", ".md", ".toml", ".json", ".jsonl", ".yml",
    ".yaml", ".html", ".css", ".txt", ".cfg", ".tscn", ".tres", ".cs", ".ps1", ".gdshader",
}


@dataclass(frozen=True, order=True)
class Finding:
    rule: str
    path: str
    name: str
    line: int = 0

    def key(self) -> tuple[str, str, str]:
        return (self.rule, self.path, self.name)


def blank_rust(src: str) -> str:
    def spaces(m: re.Match) -> str:
        return re.sub(r"[^\n]", " ", m.group(0))

    return RUST_SKIP.sub(spaces, src)


def block_end(blanked: str, start: int) -> int:
    nested = 0
    brace = -1
    for i in range(start, len(blanked)):
        c = blanked[i]
        if c in "([":
            nested += 1
        elif c in ")]":
            nested -= 1
        elif nested == 0 and c in ";,":
            return i + 1
        elif nested == 0 and c == "{":
            brace = i
            break
    if brace < 0:
        return len(blanked)
    depth = 0
    for i in range(brace, len(blanked)):
        c = blanked[i]
        if c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
            if depth == 0:
                return i + 1
    return len(blanked)


def test_spans(blanked: str) -> list[tuple[int, int]]:
    spans = []
    for m in CFG_TEST.finditer(blanked):
        if spans and m.start() < spans[-1][1]:
            continue
        spans.append((m.start(), block_end(blanked, m.end())))
    return spans


def test_modules(path: str, blanked: str) -> list[str]:
    here = PurePosixPath(path)
    base = here.parent if here.name in ("mod.rs", "lib.rs", "main.rs") else here.with_suffix("")
    out = []
    for m in CFG_TEST.finditer(blanked):
        mod = TEST_MOD.match(blanked, m.end())
        if mod:
            out += [f"{base / mod.group(1)}.rs", f"{base / mod.group(1)}/"]
    return out


def in_tests_dir(path: str) -> bool:
    return any(part in ("tests", "benches", "examples") for part in PurePosixPath(path).parts[:-1])


def library_source(path: str, files: dict[str, str]) -> bool:
    parts = PurePosixPath(path).parts
    if len(parts) < 4 or parts[0] != "crates" or parts[2] != "src" or parts[3] == "bin":
        return False
    return f"crates/{parts[1]}/src/lib.rs" in files


class RustIndex:
    def __init__(self, files: dict[str, str]):
        self.files = {p: s for p, s in files.items() if p.endswith(".rs")}
        self.blanked = {p: blank_rust(s) for p, s in self.files.items()}
        test_paths = [t for p, b in self.blanked.items() for t in test_modules(p, b)]
        self.test_file = {
            p: in_tests_dir(p) or any(p == t or (t.endswith("/") and p.startswith(t)) for t in test_paths)
            for p in self.files
        }
        self.spans = {p: ([] if self.test_file[p] else test_spans(b)) for p, b in self.blanked.items()}
        self.live = Counter()
        self.tested = Counter()
        self.tests: dict[str, bytearray] = {}
        self.under_allow: list[tuple[str, int, str]] = []
        self.judged: list[Item] = []
        for path in self.files:
            self._index(path)

    def _index(self, path: str) -> None:
        src, blanked = self.files[path], self.blanked[path]
        test = bytearray(len(src) + 1)
        if self.test_file[path]:
            test = bytearray(b"\x01") * (len(src) + 1)
        for a, b in self.spans[path]:
            test[a:b] = b"\x01" * (b - a)
        header = bytearray(len(src) + 1)
        for m in IMPL_LINE.finditer(blanked):
            header[m.start() : m.end()] = b"\x01" * (m.end() - m.start())
        for m in WORD.finditer(src):
            if not header[m.start()]:
                (self.tested if test[m.start()] else self.live)[m.group(0)] += 1
        self.tests[path] = test
        blanket = bool(BLANKET.search(blanked))
        library = library_source(path, self.files)
        for m in RUST_ITEM.finditer(blanked):
            name, at = m.group("name"), m.start("name")
            (self.tested if test[at] else self.live)[name] -= 1
            public = (m.group("vis") or "").strip() == "pub"
            line = blanked.count("\n", 0, at) + 1
            if blanket:
                self.under_allow.append((path, line, name))
            elif library and public and not test[at] and name not in CALLED_BY_NAME:
                self.judged.append(Item(path, line, name, m.group("kind"), m.start(), at))

    def findings(self, keep: list[dict]) -> list[Finding]:
        out = [
            Finding("rust-unused", path, name, line)
            for path, line, name in self.under_allow
            if self.live[name] + self.tested[name] <= 0
        ]
        sources = {p: Source(p, src, self.blanked[p]) for p, src in self.files.items()}
        kept = {(entry.get("path"), entry.get("name")) for entry in keep}
        roots = [i for i in self.judged if (i.path, i.name) in kept or (i.path, "*") in kept]
        uses = Uses(sources, self.judged, self.tests)
        kept_and_dead = {id(i) for i in roots} - uses.reached_from([])
        live = uses.reached_from(roots) - kept_and_dead
        of_test_crates = [i for i in self.judged if i.path.startswith(TEST_CRATES)]
        used_by_tests = uses.reached_from([i for i in of_test_crates if id(i) in uses.tested])
        live |= used_by_tests & {id(i) for i in of_test_crates}
        for item in self.judged:
            in_tests = id(item) in uses.tested
            if id(item) in live:
                continue
            out.append(Finding("rust-test-only" if in_tests else "rust-unused", item.path, item.name, item.line))
        return out

    def suppressions(self) -> list[Finding]:
        out = []
        for path, src in self.files.items():
            for m in SUPPRESSION.finditer(src):
                if self.blanked[path][m.start()] != "#":
                    continue
                out.append(Finding("suppression", path, m.group(0), src.count("\n", 0, m.start()) + 1))
        return out


def copied(files: dict[str, str]) -> set[str]:
    manifest = files.get("skills/copied.json")
    if manifest is None:
        return set()
    out = set()
    for entry in json.loads(manifest)["skills"]:
        out.update(f"skills/{entry['name']}/{rel}" for rel in entry["copied_files"])
    return out


def is_test_script(path: str) -> bool:
    name = PurePosixPath(path).name
    return bool(TEST_FILE.search(path)) or name == "conftest.py" or in_tests_dir(path)


def python_defs(path: str, src: str) -> list[tuple[str, int]]:
    try:
        tree = ast.parse(src)
    except SyntaxError:
        return []
    out = []
    for node in ast.walk(tree):
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
            out.append((node.name, node.lineno))
    for node in tree.body:
        if isinstance(node, ast.Assign) and len(node.targets) == 1 and isinstance(node.targets[0], ast.Name):
            out.append((node.targets[0].id, node.lineno))
    return out


def script_defs(path: str, src: str) -> list[tuple[str, int]]:
    if path.endswith(".py"):
        return python_defs(path, src)
    if path.endswith(".gd"):
        return [(m.group(1), src.count("\n", 0, m.start()) + 1) for m in GD_FUNC.finditer(src)]
    if path.endswith((".js", ".mjs")):
        return [(m.group(1) or m.group(2), src.count("\n", 0, m.start()) + 1) for m in JS_DEF.finditer(src)]
    return []


def exempt_script_name(path: str, name: str) -> bool:
    if name.startswith("__") and name.endswith("__"):
        return True
    if path.endswith(".py"):
        return name in PY_HOOKS or name.startswith(PY_DISPATCH) or name.startswith(("test_", "Test"))
    if path.endswith(".gd"):
        return name.startswith(("_", "test_", "before_", "after_"))
    return False


def script_findings(files: dict[str, str]) -> list[Finding]:
    skip = copied(files)
    words = Counter()
    for path, src in files.items():
        words.update(m.group(0) for m in re.finditer(r"[A-Za-z_$][A-Za-z0-9_$]*", src))
    defs = {
        path: script_defs(path, src)
        for path, src in files.items()
        if path.endswith((".py", ".gd", ".js", ".mjs"))
    }
    defined = Counter(name for found in defs.values() for name, _ in found)
    out = []
    for path, found in defs.items():
        if path in skip or is_test_script(path):
            continue
        for name, line in found:
            if exempt_script_name(path, name) or words[name] > defined[name]:
                continue
            out.append(Finding("script-unused", path, name, line))
    return out


def fixture_findings(files: dict[str, str]) -> list[Finding]:
    code = "\n".join(src for path, src in files.items() if path.endswith((".rs", ".py", ".sh", ".mjs", ".js")))
    patterns = [
        re.compile(".*".join(re.escape(part) for part in re.split(r"\{[^{}]*\}", text)))
        for text in set(re.findall(r'"([^"\n]*\{[^{}\n]*\}[^"\n]*)"', code))
        if len(re.findall(r"[A-Za-z0-9]", text.split("{")[0])) >= 4
    ]
    named: dict[str, list[tuple[str, bool]]] = {}
    for path in files:
        parts = PurePosixPath(path).parts
        if len(parts) < 5 or parts[0] != "crates" or parts[2:4] != ("tests", "fixtures"):
            continue
        name = parts[-1]
        stem = name.split(".")[0]
        hit = name in code or (len(stem) >= 4 and stem in code)
        hit = hit or any(p.search("/".join(parts[4:])) for p in patterns)
        named.setdefault(str(PurePosixPath(path).parent), []).append((path, hit))
    out = []
    for group in named.values():
        hits = sum(1 for _, hit in group if hit)
        if hits * 2 < len(group):
            continue
        out += [Finding("fixture-unused", path, PurePosixPath(path).name) for path, hit in group if not hit]
    return out


def suite_findings(files: dict[str, str]) -> list[Finding]:
    skip = copied(files)
    tests = {PurePosixPath(p) for p in files if TEST_FILE.search(p) and p not in skip and "/fixtures/" not in p}
    left = tests - run_by_a_suite(files.get(RUNNER, ""), tests)
    return [Finding("suite-unlisted", str(here), here.name) for here in left]


def run_by_a_suite(runner: str, tests: set[PurePosixPath]) -> set[PurePosixPath]:
    whole_folders = [(path, "*") for path in RUNNER_PATH.findall(RUNNER_FIND.sub("", runner))]
    suites = RUNNER_FIND.findall(runner) + whole_folders
    return {here for here in tests for root, name in suites if here.is_relative_to(root) and here.match(name)}


def all_findings(files: dict[str, str], keep: list[dict] = ()) -> list[Finding]:
    rust = RustIndex(files)
    found = rust.findings(keep) + rust.suppressions()
    found += script_findings(files) + fixture_findings(files) + suite_findings(files)
    return sorted(set(found))


def judge(found: list[Finding], keep: list[dict]) -> tuple[list[Finding], list[str]]:
    problems = []
    kept = set()
    for entry in keep:
        missing = [k for k in ("rule", "path", "name", "reason") if not str(entry.get(k, "")).strip()]
        if missing:
            problems.append(f"keep entry {json.dumps(entry)} lacks {', '.join(missing)}")
            continue
        key = (entry["rule"], entry["path"], entry["name"])
        if key in kept:
            problems.append(f"keep entry {entry['rule']} {entry['path']} {entry['name']} is listed twice")
        kept.add(key)
    def is_kept(f: Finding) -> bool:
        return f.key() in kept or (f.rule, f.path, "*") in kept

    present = {f.key() for f in found} | {(f.rule, f.path, "*") for f in found}
    for key in sorted(kept - present):
        problems.append(f"keep entry {key[0]} {key[1]} {key[2]} matches nothing now: remove it")
    return [f for f in found if not is_kept(f)], problems


def is_read(rel: str) -> bool:
    is_left_out = rel.startswith(UNREAD) or SEED_PROJECT.match(rel)
    return bool(rel) and not is_left_out and PurePosixPath(rel).suffix in TEXT_SUFFIXES


def is_small_file(path: Path) -> bool:
    return path.is_file() and path.stat().st_size <= 3_000_000


def text_of(path: Path) -> str | None:
    text = None
    with contextlib.suppress(UnicodeDecodeError):
        text = path.read_text(encoding="utf-8")
    return text


def read_tracked(root: Path) -> dict[str, str]:
    listed = subprocess.run(
        ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard"], cwd=root, check=True, capture_output=True, text=True
    ).stdout.split("\0")
    texts = {rel: text_of(root / rel) for rel in filter(is_read, listed) if is_small_file(root / rel)}
    return {rel: text for rel, text in texts.items() if text is not None}


def show(f: Finding) -> str:
    where = f"{f.path}:{f.line}" if f.line else f.path
    return f"{f.rule} {where} {f.name}"


def cmd_check(args) -> int:
    keep_path = Path(args.keep)
    keep = json.loads(keep_path.read_text()) if keep_path.is_file() else []
    found = all_findings(read_tracked(Path(args.root)), keep)
    open_findings, problems = judge(found, keep)
    print(f"dead-lint: {len(found)} findings, {len(found) - len(open_findings)} kept in {keep_path.name}")
    for f in open_findings:
        print(f"FAIL dead-lint: {show(f)}")
    for p in problems:
        print(f"FAIL dead-lint: {p}")
    if open_findings:
        print(
            "dead-lint: delete each item, or give it a caller. Only when it must stay "
            "unused, add it to scripts/deadcode/keep.json with the reason."
        )
    return 1 if open_findings or problems else 0


def cmd_list(args) -> int:
    for f in all_findings(read_tracked(Path(args.root))):
        print(show(f))
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="cmd", required=True)
    check = sub.add_parser("check")
    check.add_argument("--root", default=str(ROOT))
    check.add_argument("--keep", default=str(KEEP))
    check.set_defaults(run=cmd_check)
    listing = sub.add_parser("list")
    listing.add_argument("--root", default=str(ROOT))
    listing.set_defaults(run=cmd_list)
    args = parser.parse_args(argv)
    return args.run(args)


if __name__ == "__main__":
    sys.exit(main())
