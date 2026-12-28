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

from rust_uses import Item, Uses, locate_all, mentions_of, sources_of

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

ADVICE = (
    "dead-lint: delete each item, or give it a caller. Only when it must stay "
    "unused, add it to scripts/deadcode/keep.json with the reason."
)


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


def test_files(blanked: dict[str, str]) -> set[str]:
    named = [t for path, text in blanked.items() for t in test_modules(path, text)]
    folders = tuple(t for t in named if t.endswith("/"))
    return {p for p in blanked if in_tests_dir(p) or p in named or p.startswith(folders)}


def marked(length: int, spans: list[tuple[int, int]]) -> bytearray:
    flags = bytearray(length + 1)
    for a, b in spans:
        flags[a:b] = b"\x01" * (b - a)
    return flags


def test_flags(blanked: dict[str, str]) -> dict[str, bytearray]:
    """Return for each file 1 flag per character: whether only a test build holds it."""
    only_tests = test_files(blanked)
    return {
        p: marked(len(text), [(0, len(text) + 1)] if p in only_tests else test_spans(text)) for p, text in blanked.items()
    }


def item_of(path: str, blanked: str, m: re.Match) -> Item:
    at = m.start("name")
    return Item(path, blanked.count("\n", 0, at) + 1, m.group("name"), m.group("kind"), m.start(), at)


def is_public(m: re.Match) -> bool:
    return (m.group("vis") or "").strip() == "pub" and m.group("name") not in CALLED_BY_NAME


def finding_of(rule: str, item: Item) -> Finding:
    return Finding(rule, item.path, item.name, item.line)


class RustIndex:
    def __init__(self, files: dict[str, str]):
        self.files = {p: s for p, s in files.items() if p.endswith(".rs")}
        self.blanked = {p: blank_rust(s) for p, s in self.files.items()}
        self.tests = test_flags(self.blanked)
        self.mentions = Counter()
        self.under_allow: list[Item] = []
        self.judged: list[Item] = []
        for path in self.files:
            self._count_words(path)
            self._read_items(path)

    def _count_words(self, path: str) -> None:
        src = self.files[path]
        header = marked(len(src), [m.span() for m in IMPL_LINE.finditer(self.blanked[path])])
        self.mentions.update(m.group() for m in WORD.finditer(src) if not header[m.start()])

    def _read_items(self, path: str) -> None:
        blanked = self.blanked[path]
        found = {item_of(path, blanked, m): is_public(m) for m in RUST_ITEM.finditer(blanked)}
        self.mentions.subtract(item.name for item in found)
        if BLANKET.search(blanked):
            self.under_allow += found
        elif library_source(path, self.files):
            self.judged += [i for i, public in found.items() if public and not self.tests[path][i.name_at]]

    def findings(self, keep: list[dict]) -> list[Finding]:
        sources = sources_of(self.files, self.blanked)
        locate_all(sources, self.judged)
        uses = Uses(sources, self.judged, mentions_of(sources, self.judged, self.tests))
        live = self.live(uses, keep)
        dead = [i for i in self.judged if id(i) not in live]
        return self.unused_under_allow() + [
            finding_of("rust-test-only" if id(i) in uses.tested else "rust-unused", i) for i in dead
        ]

    def unused_under_allow(self) -> list[Finding]:
        return [finding_of("rust-unused", i) for i in self.under_allow if self.mentions[i.name] <= 0]

    def live(self, uses: Uses, keep: list[dict]) -> set[int]:
        """Return the ids of the items that the product or a kept item reaches, and in a test crate also a test."""
        roots = self.kept_items(keep)
        kept_and_dead = {id(i) for i in roots} - uses.reached_from([])
        return uses.reached_from(roots) - kept_and_dead | self.live_in_test_crates(uses)

    def kept_items(self, keep: list[dict]) -> list[Item]:
        kept = {(entry.get("path"), entry.get("name")) for entry in keep}
        return [i for i in self.judged if kept & {(i.path, i.name), (i.path, "*")}]

    def live_in_test_crates(self, uses: Uses) -> set[int]:
        items = [i for i in self.judged if i.path.startswith(TEST_CRATES)]
        used_by_tests = uses.reached_from([i for i in items if id(i) in uses.tested])
        return used_by_tests & {id(i) for i in items}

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


def read_keep(path: Path) -> list[dict]:
    return json.loads(path.read_text()) if path.is_file() else []


def failure_lines(open_findings: list[Finding], problems: list[str]) -> list[str]:
    lines = [f"FAIL dead-lint: {failure}" for failure in [*map(show, open_findings), *problems]]
    return [*lines, ADVICE] if open_findings else lines


def cmd_check(args) -> int:
    keep_path = Path(args.keep)
    keep = read_keep(keep_path)
    found = all_findings(read_tracked(Path(args.root)), keep)
    open_findings, problems = judge(found, keep)
    print(f"dead-lint: {len(found)} findings, {len(found) - len(open_findings)} kept in {keep_path.name}")
    for line in failure_lines(open_findings, problems):
        print(line)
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
