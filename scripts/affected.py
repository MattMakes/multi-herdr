#!/usr/bin/env python3
"""Choose the suites that a change can affect, for the gate and for CI.

    affected.py [<base>]           the choice, 1 line for each suite
    affected.py --all              every suite
    affected.py --push             no suite when HEAD holds the tree of a pull
                                   request that passed every suite, else all
    affected.py ... --github       the choice as outputs of a GitHub job

The first line is `base` and the commit that the script suites compare with.
Each other line is `run` or `skip`, the suite, the arguments of its command and
the reason, with a tab between them. Without a base the choice compares with
the run branch of a horch worktree, else with main. A file that no rule knows
chooses every suite.
"""

from __future__ import annotations

import argparse
import fnmatch
import json
import os
import re
import subprocess
import sys
from collections import defaultdict
from collections.abc import Iterator
from dataclasses import dataclass, field
from functools import cached_property
from pathlib import Path, PurePosixPath

ROOT = Path(__file__).resolve().parents[1]
EMPTY_TREE = "4b825dc642cb6eb9a060e54bf8d69288fbee4904"
COMPLETE = "Every suite passed on the tree"

SUITES = (
    "text", "format", "build", "clippy", "release-lint", "docs", "tests", "read-tests", "roster",
    "requirements", "dependencies", "telemetry", "other", "skill-intake", "app-recreate", "godot",
    "windows", "deny",
)
CHOOSES_ALL = (
    "Cargo.lock", "Cargo.toml", "rust-toolchain.toml", ".cargo/config.toml", ".cargo/git-template",
    ".github/workflows/ci.yml", "scripts/affected.py", "scripts/phase-gate.sh",
)
EMBEDDING_CRATE = "horch-core"
EVERY_TEST = ""
EMBEDDED_TEXT = {
    "teammates": (EMBEDDING_CRATE, EVERY_TEST),
    "skills": (EMBEDDING_CRATE, r"skill|workflow|wf-"),
    "workflows": (EMBEDDING_CRATE, r"skill|workflow|wf-"),
    "crates/horch/ui": ("horch", r"telemetry"),
    "crates/horch/review-ui": ("horch", r"review"),
}
HARNESS_CRATE = "horch-e2e"
STARTED_BINARIES = {"horch": "crates/horch-e2e/src/harness.rs",
                    "ui-prop-tester": "crates/horch-e2e/tests/telemetry_skill_graph_prop.rs"}
READ_BY_SUITE = {
    "other": ("skills", "tests/skills", "scripts", "crates/horch/ui", "crates/horch/ui-tests",
              "crates/horch-core/src/skills/catalog.rs"),
    "requirements": ("docs/specs", "scripts/check-req-coverage.sh"),
    "dependencies": ("crates/*/Cargo.toml", "crates/horch-core/tests/nfr.rs", "scripts/check-deps.sh",
                     ".github/workflows/release.yml"),
    "telemetry": ("scripts/verify-telemetry-e2e.sh",),
    "godot": ("scripts/godot", "skills", "teammates"),
    "deny": ("deny.toml",),
}
ONLY_TEXT = (
    "docs", "eval-results", "herdr-docs", "changelog.d", "ai_docs", ".claude", "scripts/live",
    "scripts/dev", "crates/*.md", "AGENTS.md", "README.md", "GLOSSARY.md", "CHANGELOG.md",
    ".cargo/mutants.toml", ".github/dependabot.yml",
)
LINTS = {"source": ("clippy", "docs", "release-lint"), "test": ("clippy",)}
CRATE_ROOTS = ("/src/lib.rs", "/src/main.rs")
UNIT = "--lib --bins"
EVERY_TARGET = "*"
SCRIPT_RUNNER = "scripts/script-tests.sh"
OTHER_TESTS = ("tests/skills", "scripts/*/tests", "scripts/live/*/tests", "crates/horch/ui-tests")

TEST_FILE = re.compile(r"crates/[^/]+/tests/")
LITERAL = re.compile(r'"((?:[^"\\\n]|\\.)*)"')
ROOT_FOLDER = re.compile(r'"\.\./\.\."|\brepo(?:_root|_file)?\(|\broot\b')
READS_ROOT = re.compile(r'\.\./\.\."|\brepo_(?:root\(\)|file\()|\bnth\(2\)|\.parent\(\)\s*\.unwrap\(\)\s*\.parent\(\)')
LIST_OF_NAMES = re.compile(r'\[\s*"[^"]*"|^\s*"[^"]*",?\s*$')
CRATE_FOLDER = re.compile(r"CARGO_MANIFEST_DIR|\b(?:core|crate|manifest)_dir\(")
READS_SIBLING_CRATES = re.compile(r'CARGO_MANIFEST_DIR"\)\)\s*\.join\("\.\."\)')
EMBEDS = re.compile(r'(?:include_(?:str|bytes)!\(\s*|#\[path = )"([^"]+)"')
TEST_NAME = re.compile(r"#\[test\]\s*(?:#\[[^\]]*\]\s*)*fn\s+(\w+)")
MODULE = re.compile(r"^(?:pub )?mod \w+;", re.M)
SCRIPT_PATH = re.compile(r"[\w.\-]+(?:/[\w.\-]+)+")
SUITE_FILES = re.compile(r"^ +step_if_changed ([\w-]+) +(.*?) -- ", re.M)
REQUIREMENT_TEST = re.compile(r"^-.*\bfn ([a-z]{3}_\d\d_\w+)", re.M)


class Unreadable(Exception):
    pass


@dataclass
class Crate:
    name: str
    folder: str
    needs: set[str]
    test_targets: dict[str, str]
    has_library: bool


@dataclass
class Choice:
    reasons: dict[str, str] = field(default_factory=dict)
    crates: dict[str, str] = field(default_factory=dict)
    with_new_code: set[str] = field(default_factory=set)
    linted: set[str] = field(default_factory=set)
    readers: dict[tuple[str, str], set[str]] = field(default_factory=lambda: defaultdict(set))
    unknown: list[str] = field(default_factory=list)
    everything: bool = False
    base: str = EMPTY_TREE
    idle_reason: str = "no changed file can affect it"

    def add(self, suite: str, *reasons: str) -> None:
        self.reasons |= {suite: reason for reason in reasons[:1] if suite not in self.reasons}

    def add_crates(self, names: set[str], reason: str) -> None:
        self.crates |= {name: reason for name in sorted(names - self.crates.keys())}


def main(argv: list[str]) -> int:
    args = options(argv)
    repo = Repository(ROOT)
    try:
        choice = chosen(repo, args)
    except (Unreadable, OSError) as fault:
        choice = every_suite(str(fault))
    print("\n".join(table(repo, choice)), file=sys.stderr if args.github else sys.stdout)
    print(f"tree={repo.tree()}\nchoice={json.dumps(outputs_of(repo, choice))}\n" if args.github else "", end="")
    return 0


def options(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Choose the suites that a change can affect.")
    parser.add_argument("base", nargs="?")
    for flag in ("--all", "--github", "--push"):
        parser.add_argument(flag, action="store_true")
    return parser.parse_args(argv)


def chosen(repo: Repository, args: argparse.Namespace) -> Choice:
    if args.push:
        return choice_for_push(repo)
    if args.all:
        return every_suite("every suite is asked for")
    base = repo.fork(args.base) if args.base else repo.default_base()
    changed = repo.changed(base)
    return choose(repo, base, changed)


def choice_for_push(repo: Repository) -> Choice:
    tree = repo.tree()
    run = run_that_passed(repo, f"{COMPLETE} {tree}")
    if run is None:
        return every_suite(f"no pull request passed every suite on the tree {tree}")
    return Choice(idle_reason=f"run {run} of the pull request passed every suite on the tree {tree}")


def run_that_passed(repo: Repository, job: str) -> str | None:
    passed = '.jobs[] | select(.conclusion == "success") | .name'
    runs = runs_of_the_pull_request(repo)
    return next((run for run in runs if job in repo.github(f"actions/runs/{run}/jobs?per_page=100", passed)), None)


def runs_of_the_pull_request(repo: Repository) -> Iterator[str]:
    commit = repo.git("rev-parse", "HEAD").strip()
    merged = '.[] | select(.merged_at != null and .base.ref == "main") | .head.sha'
    runs = "actions/workflows/ci.yml/runs?event=pull_request&status=success&head_sha="
    for head in repo.github(f"commits/{commit}/pulls", merged):
        yield from repo.github(runs + head, ".workflow_runs[].id")


def every_suite(reason: str) -> Choice:
    return Choice(everything=True, reasons={suite: reason for suite in SUITES if suite != "read-tests"})


def choose(repo: Repository, base: str, changed: list[str]) -> Choice:
    fixed = [path for path in changed if matches(path, CHOOSES_ALL)]
    if fixed:
        return every_suite(f"{fixed[0]} can change the result of every suite")
    choice = Choice(base=base)
    for path in changed:
        choose_for(repo, choice, path)
    add_followers(repo, choice)
    return every_suite(f"no rule knows {choice.unknown[0]}") if choice.unknown else choice


def choose_for(repo: Repository, choice: Choice, path: str) -> None:
    choice.add("text", f"{path} is text")
    rules = (add_embedded, add_code, add_scripts, repo.links.add_readers)
    known = [rule(repo, choice, path) for rule in rules]
    if not any(known) and not matches(path, ONLY_TEXT):
        choice.unknown.append(path)


def add_code(repo: Repository, choice: Choice, path: str) -> bool:
    crate = repo.crate_of(path)
    part = part_of(crate, path)
    add_lint(choice, crate, part, path)
    if part == "source":
        add_crate(repo, choice, crate.name, path)
        choice.add("windows", path)
    return part in ("source", "page")


def part_of(crate: Crate | None, path: str) -> str:
    if crate is None or path.endswith("/AGENTS.md"):
        return "none"
    is_page = matches(path, (f"{crate.folder}/ui-tests", *EMBEDDED_TEXT))
    source = "test" if is_test(path) else "source"
    return "page" if is_page else source


def add_lint(choice: Choice, crate: Crate | None, part: str, path: str) -> None:
    suites = LINTS.get(part, ()) if path.endswith((".rs", ".toml")) else ()
    choice.linted |= {crate.name} if suites else set()
    choice.add("format", *[path] * path.endswith(".rs"))
    for suite in suites:
        choice.add(suite, path)


def add_embedded(repo: Repository, choice: Choice, path: str) -> bool:
    texts = [text for folder, text in EMBEDDED_TEXT.items() if matches(path, (folder,))]
    for crate, words in texts:
        add_text(repo, choice, (crate, words), path)
    return bool(texts)


def add_text(repo: Repository, choice: Choice, text: tuple[str, str], path: str) -> None:
    crate, words = text
    choice.add("windows", path)
    if words == EVERY_TEST:
        add_crate(repo, choice, crate, f"its build embeds {path}")
        return
    choice.add_crates(repo.users_of(crate) - {HARNESS_CRATE}, f"it holds {path}")
    repo.links.add_tests_that_name(choice, words)


def add_scripts(repo: Repository, choice: Choice, path: str) -> bool:
    suites = [suite for suite, read in repo.read_by_suite.items() if matches(path, read)]
    for suite in suites:
        choice.add(suite, path)
    return bool(suites)


def add_crate(repo: Repository, choice: Choice, name: str, reason: str) -> None:
    users = repo.users_of(name) - choice.with_new_code
    choice.with_new_code |= users
    choice.add_crates(users & {name}, reason)
    choice.add_crates(users, f"it uses {name}: {reason}")


def add_followers(repo: Repository, choice: Choice) -> None:
    started = sorted(STARTED_BINARIES.keys() & choice.with_new_code)
    for name in started:
        repo.links.add_reader(choice, STARTED_BINARIES[name])
    dropped = repo.dropped_requirement_tests(choice.base)
    choice.add("requirements", *[f"the change removes or moves {line}" for line in dropped])
    choice.readers = {key: tests for key, tests in choice.readers.items() if tests and key[0] not in choice.crates}
    add_rust_suites(choice)


def add_rust_suites(choice: Choice) -> None:
    tested = [f"{name}: {reason}" for name, reason in choice.crates.items()]
    reading = [f"{name} {target} reads a changed file" for name, target in choice.readers]
    choice.add("tests", *tested)
    choice.add("read-tests", *reading)
    choice.add("build", *tested, *reading)
    choice.add("telemetry", *reasons_for(choice, HARNESS_CRATE))
    choice.add("roster", *reasons_for(choice, EMBEDDING_CRATE))


def reasons_for(choice: Choice, crate: str) -> list[str]:
    return [reason for name, reason in choice.crates.items() if name == crate]


@dataclass
class Source:
    crate: str
    folder: str
    reads_root: bool
    reads_siblings: bool

    def bases_of(self, line: str, named: str) -> list[str]:
        root = ["."] * self.reads_root
        if "/" in named:
            return [self.crate, self.folder, *root]
        own = [self.crate] * bool(CRATE_FOLDER.search(line))
        return ["crates"] * self.reads_siblings + own + root * names_root_entry(line)


class Links:
    """The files outside its own code that a Rust source names."""

    def __init__(self, repo: Repository) -> None:
        self.repo = repo
        sources = [path for path in repo.files if path.endswith(".rs") and repo.crate_of(path)]
        self.text = {path: repo.read(path) for path in sources}
        self.embedded = {path: self.embedded_by(path, text) for path, text in self.text.items()}
        self.read = {path: self.read_by(path, text) for path, text in self.text.items()}

    def embedded_by(self, source: str, text: str) -> set[str]:
        folder = str(PurePosixPath(source).parent)
        return {place for named in EMBEDS.findall(text) for place in self.repo.existing([folder], named)}

    def read_by(self, path: str, text: str) -> set[str]:
        crate = self.repo.crate_of(path).folder
        roots = bool(READS_ROOT.search(text)), bool(READS_SIBLING_CRATES.search(text))
        source = Source(crate, str(PurePosixPath(path).parent), *roots)
        names = [(line, named) for line in text.splitlines() for named in LITERAL.findall(line)]
        return {place for line, named in names
                for place in self.repo.existing(source.bases_of(line, named), named)}

    def add_readers(self, repo: Repository, choice: Choice, path: str) -> bool:
        places = {path, *map(str, PurePosixPath(path).parents)} - {"."}
        embedding = sources_of(self.embedded, places)
        reading = sources_of(self.read, places) | set(filter(is_test, embedding))
        reading |= {path} if is_own_reader(path, reading) else set()
        for source in reading:
            self.add_reader(choice, source)
        self.add_embedding_crates(choice, path, embedding - set(filter(is_test, embedding)))
        return bool(embedding | reading)

    def add_embedding_crates(self, choice: Choice, path: str, embedding: set[str]) -> None:
        is_text = matches(path, tuple(EMBEDDED_TEXT))
        code = {self.repo.crate_of(source).name: source for source in sorted(embedding) if not is_text}
        for name, source in code.items():
            add_crate(self.repo, choice, name, f"{source} embeds {path}")

    def add_tests_that_name(self, choice: Choice, words: str) -> None:
        named = re.compile(words, re.I)
        tests = {path: text for path, text in self.text.items()
                 if path.startswith(f"crates/{HARNESS_CRATE}/tests/") and not path.endswith("/all.rs")}
        choice.readers[HARNESS_CRATE, "all"] |= {
            f"{module_of(path)}::" for path, text in tests.items() if TEST_NAME.search(text) and named.search(text)}

    def add_reader(self, choice: Choice, source: str) -> None:
        crate = self.repo.crate_of(source)
        if crate.name == HARNESS_CRATE and not is_test(source):
            return add_crate(self.repo, choice, crate.name, f"{source} reads or starts a changed part")
        joint = "all" if "all" in crate.test_targets.values() else EVERY_TARGET
        target = crate.test_targets.get(source, joint) if is_test(source) else UNIT
        choice.readers[crate.name, target].update(self.tests_of(crate, source))

    def tests_of(self, crate: Crate, source: str) -> list[str]:
        text = self.text.get(source, "")
        tests = TEST_NAME.findall(text)
        is_target = source in crate.test_targets
        if not tests or is_target and not MODULE.search(text):
            return [""]
        return tests if is_target or source.endswith(CRATE_ROOTS) else self.module_filter(crate, source)

    def module_filter(self, crate: Crate, source: str) -> list[str]:
        module = module_of(source)
        uses = re.compile(rf"\b(?:crate|super)::[^;\n]*\b{re.escape(module)}\b")
        others = set(filter(re.compile(f"{crate.folder}/tests/").match, self.text)) - {source}
        return [""] if any(uses.search(self.text[path]) for path in others) else [f"{module}::"]


class Repository:
    def __init__(self, root: Path) -> None:
        self.root = root
        self.files: set[str] = set()
        self.folders: set[str] = set()
        self.crates = self.read_crates()
        self.add_files(self.paths("ls-files", "--cached", "--others", "--exclude-standard"))

    def read_crates(self) -> dict[str, Crate]:
        command = ["cargo", "metadata", "--no-deps", "--offline", "--format-version", "1"]
        done = self.run(*command)
        if done.returncode:
            sys.exit(f"affected: cargo metadata failed: {done.stderr.strip()}")
        return {crate.name: crate for crate in map(self.crate, json.loads(done.stdout)["packages"])}

    def crate(self, package: dict) -> Crate:
        return Crate(
            name=package["name"],
            folder=self.within(package["manifest_path"]).rpartition("/")[0],
            needs={need["name"] for need in package["dependencies"] if need.get("path")},
            test_targets={self.within(target["src_path"]): target["name"]
                          for target in package["targets"] if "test" in target["kind"]},
            has_library=any("lib" in target["kind"] for target in package["targets"]),
        )

    def within(self, path: str) -> str:
        return Path(path).relative_to(self.root).as_posix()

    def add_files(self, paths: list[str]) -> None:
        self.files.update(paths)
        for path in paths:
            self.folders.update(str(parent) for parent in PurePosixPath(path).parents)
        self.folders.discard(".")

    def git(self, *args: str) -> str:
        return self.output("git", *args)

    def github(self, address: str, query: str) -> list[str]:
        return self.output("gh", "api", f"repos/{{owner}}/{{repo}}/{address}", "--jq", query).split("\n")[:-1]

    def output(self, *command: str) -> str:
        done = self.run(*command)
        if done.returncode:
            raise Unreadable(f"{' '.join(command[:2])} failed: {done.stderr.strip()}")
        return done.stdout

    def run(self, *command: str) -> subprocess.CompletedProcess[str]:
        return subprocess.run(command, cwd=self.root, capture_output=True, text=True, errors="replace")

    def tree(self) -> str:
        return self.git("rev-parse", "HEAD^{tree}").strip()

    def paths(self, *args: str) -> list[str]:
        return [path for path in self.git(*args, "-z").split("\0") if path]

    def read(self, path: str) -> str:
        file = self.root / path
        return file.read_text(encoding="utf-8", errors="replace") if file.is_file() else ""

    def crate_of(self, path: str) -> Crate | None:
        return next((c for c in self.crates.values() if path.startswith(c.folder + "/")), None)

    def users_of(self, name: str) -> set[str]:
        users = {name}
        for _ in self.crates:
            users |= {crate.name for crate in self.crates.values() if crate.needs & users}
        return users

    def default_base(self) -> str:
        run = re.match(r"(.+)-T\d+-", self.git("branch", "--show-current"))
        names = [*([run[1]] if run else []), "main", "origin/main"]
        forks = [self.run("git", "merge-base", "HEAD", name) for name in names]
        known = [fork.stdout.strip() for fork in forks if not fork.returncode]
        if not known:
            raise Unreadable("no base to compare with")
        return known[0]

    def changed(self, base: str) -> list[str]:
        paths = self.paths("diff", "--name-only", "--no-renames", base)
        paths += self.paths("ls-files", "--others", "--exclude-standard")
        self.add_files(paths)
        return sorted(set(paths))

    def fork(self, base: str) -> str:
        return self.git("merge-base", "HEAD", base).strip()

    def dropped_requirement_tests(self, base: str) -> list[str]:
        return REQUIREMENT_TEST.findall(self.git("diff", "-U0", base, "--", "crates/*.rs"))

    def existing(self, bases: list[str], named: str) -> set[str]:
        fixed = named.split("{")[0].split("\\")[0].lstrip("/")
        if not fixed.strip("./"):
            return set()
        whole = {os.path.normpath(os.path.join(base, fixed)) for base in bases}
        return {place for place in whole if place in self.files or place in self.folders}

    @cached_property
    def links(self) -> Links:
        return Links(self)

    @cached_property
    def read_by_suite(self) -> dict[str, tuple[str, ...]]:
        script = self.read(SCRIPT_RUNNER).replace("\\\n", " ")
        lists = {name: tuple(paths.replace("'", "").split()) for name, paths in SUITE_FILES.findall(script)}
        slow = {suite: (SCRIPT_RUNNER, *lists.pop(suite)) for suite in ("skill-intake", "app-recreate")}
        named = {path for paths in lists.values() for path in paths if "$" not in path}
        other = (*READ_BY_SUITE["other"], *named, *self.named_by_script_tests())
        return READ_BY_SUITE | slow | {"other": other}

    def named_by_script_tests(self) -> set[str]:
        tests = [path for path in self.files if matches(path, OTHER_TESTS) and "/fixtures/" not in path]
        names = {name for path in tests for name in SCRIPT_PATH.findall(self.read(path))}
        folders = {name for name in names & self.folders if not name.startswith("crates/")}
        return names & self.files | folders


def is_test(path: str) -> bool:
    return bool(TEST_FILE.match(path))


def is_own_reader(path: str, reading: set[str]) -> bool:
    return is_test(path) and (path.endswith(".rs") or not reading)


def sources_of(links: dict[str, set[str]], places: set[str]) -> set[str]:
    return {source for source, named in links.items() if named & places}


def module_of(source: str) -> str:
    path = PurePosixPath(source)
    return path.parent.name if path.name == "mod.rs" else path.stem


def names_root_entry(line: str) -> bool:
    return bool(ROOT_FOLDER.search(line) or LIST_OF_NAMES.search(line))


def matches(path: str, patterns: tuple[str, ...]) -> bool:
    return any(
        path == pattern or fnmatch.fnmatchcase(path, pattern) or fnmatch.fnmatchcase(path, pattern + "/*")
        for pattern in patterns
    )


def table(repo: Repository, choice: Choice) -> list[str]:
    rows = [row for suite in SUITES for row in rows_of(repo, choice, suite)]
    return [f"base\t{choice.base}\t\t", *rows]


def rows_of(repo: Repository, choice: Choice, suite: str) -> list[str]:
    reason = choice.reasons.get(suite)
    if reason is None:
        return [f"skip\t{suite}\t\t{choice.idle_reason}"]
    commands = arguments_of(repo, choice, suite)
    return [f"run\t{suite}\t{arguments}\t{reason}" for arguments in commands]


def arguments_of(repo: Repository, choice: Choice, suite: str) -> list[str]:
    if suite == "read-tests":
        return read_tests(choice)
    names = crates_of(choice)
    return [packages(repo, choice, names[suite]) if suite in names else ""]


def crates_of(choice: Choice) -> dict[str, set[str]]:
    tested = set(choice.crates)
    reading = {name for name, _ in choice.readers}
    started = STARTED_BINARIES.keys() if HARNESS_CRATE in tested | reading else set()
    return {
        "build": tested | reading | started, "tests": tested, "docs": tested, "release-lint": tested,
        "clippy": tested | choice.linted,
    }


def outputs_of(repo: Repository, choice: Choice) -> dict[str, object]:
    suites = {suite.replace("-", "_"): suite in choice.reasons for suite in SUITES}
    script_suites = {"other": "text", "skill-intake": "skill-intake", "app-recreate": "app-recreate"}
    return suites | crate_outputs(repo, choice) | {
        "everything": choice.everything,
        "script_base": choice.base,
        "script_suites": [part for part, suite in script_suites.items() if suite in choice.reasons],
        "named_tests": read_tests(choice),
    }


def crate_outputs(repo: Repository, choice: Choice) -> dict[str, object]:
    names = crates_of(choice)
    started = STARTED_BINARIES.keys() if HARNESS_CRATE in names["build"] else set()
    return test_outputs(repo, choice) | {
        "test_crates": packages(repo, choice, names["tests"]),
        "clippy_crates": packages(repo, choice, names["clippy"]),
        "docs_crates": packages(repo, choice, names["docs"]),
        "started_crates": "" if choice.everything else packages(repo, choice, started),
    }


def test_outputs(repo: Repository, choice: Choice) -> dict[str, object]:
    tested = tested_crates(repo, choice)
    libraries = {crate.name for crate in tested if crate.has_library}
    integration = {crate.name for crate in tested if crate.test_targets}
    return {
        "library_crates": packages(repo, choice, libraries),
        "integration_crates": packages(repo, choice, integration),
        "test_parts": [part for part, crates in (("unit", tested), ("integration", integration)) if crates],
        "unit_targets": UNIT if libraries else "--bins",
    }


def tested_crates(repo: Repository, choice: Choice) -> list[Crate]:
    return [crate for crate in repo.crates.values() if choice.everything or crate.name in choice.crates]


def packages(repo: Repository, choice: Choice, names: set[str]) -> str:
    chosen = [f"-p {name}" for name in repo.crates if name in names]
    return "--workspace" if choice.everything else " ".join(chosen)


def read_tests(choice: Choice) -> list[str]:
    return [named_command(*key, tests) for key, tests in sorted(choice.readers.items())]


def named_command(crate: str, target: str, tests: set[str]) -> str:
    chosen = f"-p {crate} " + (target if target == UNIT else f"--test {target}")
    return chosen if "" in tests else f"{chosen} -- {' '.join(sorted(tests))}"


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
