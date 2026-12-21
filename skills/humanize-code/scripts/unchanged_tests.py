from itertools import chain
from pathlib import PurePosixPath

from history import Git
from rust_items import test_functions, test_line_ranges
from workspace import adapter_for, fail

TEST_FILE_NAMES = ("tests.rs",)
TEST_FILE_SUFFIXES = ("_test.rs",)


def changed_tests(root, base):
    git = Git(root)
    if not git.succeeds(["rev-parse", "--verify", "--quiet", f"{base}^{{commit}}"]):
        fail(f"not a commit: {base}")
    entries = [line.split("\t") for line in git.run(["diff", "--name-status", "-M", base, "--"]).splitlines()]
    return sorted({path for entry in entries for path in refused_paths(git, base, entry)})


def refused_paths(git, base, entry):
    status, old_path = entry[0][0], entry[1]
    if status == "A":
        return []
    is_readable = status == "M" and adapter_for(old_path) is not None
    refused = changes_a_test(git, base, old_path) if is_readable else is_test_path(old_path)
    return [old_path] if refused else []


def is_test_path(path):
    parts = PurePosixPath(path).parts
    name = parts[-1]
    return "tests" in parts[:-1] or name in TEST_FILE_NAMES or name.endswith(TEST_FILE_SUFFIXES)


def changes_a_test(git, base, path):
    before = git.run(["show", f"{base}:{path}"])
    after = (git.root / path).read_text(errors="replace")
    return test_lines(before, path, []) != test_lines(after, path, new_test_spans(before, after))


def new_test_spans(before, after):
    known = {name for name, _, _ in test_functions(before)}
    return [(first, last) for name, first, last in test_functions(after) if name not in known]


def test_lines(text, path, added):
    lines = text.splitlines()
    ranges = [(1, len(lines))] if is_test_path(path) else test_line_ranges(text)
    left_out = set(chain.from_iterable(added_lines(lines, first, last) for first, last in added))
    return [lines[number - 1] for first, last in ranges for number in range(first, last + 1) if number not in left_out]


def added_lines(lines, first, last):
    blank_before = first > 1 and not lines[first - 2].strip()
    blank_after = last < len(lines) and not lines[last].strip()
    return range(first - blank_before, last + 1 + (blank_after and not blank_before))
