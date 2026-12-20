from pathlib import PurePosixPath
import re

from history import Git
from rust_items import test_line_ranges
from workspace import adapter_for, fail

HUNK = re.compile(r"^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@", re.M)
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
    if is_test_path(old_path):
        return [old_path]
    edited_in_place = status == "M" and adapter_for(old_path) is not None
    return [old_path] if edited_in_place and touches_test_code(git, base, old_path) else []


def is_test_path(path):
    parts = PurePosixPath(path).parts
    name = parts[-1]
    return "tests" in parts[:-1] or name in TEST_FILE_NAMES or name.endswith(TEST_FILE_SUFFIXES)


def touches_test_code(git, base, path):
    old_ranges = test_line_ranges(git.run(["show", f"{base}:{path}"]))
    new_ranges = test_line_ranges((git.root / path).read_text(errors="replace"))
    hunks = HUNK.findall(git.run(["diff", "-U0", base, "--", path]))
    return any(hunk_touches(hunk, old_ranges, new_ranges) for hunk in hunks)


def hunk_touches(hunk, old_ranges, new_ranges):
    old_start, old_count, new_start, new_count = (int(value) if value else 1 for value in hunk)
    return overlaps(old_start, old_count, old_ranges) or overlaps(new_start, new_count, new_ranges)


def overlaps(start, count, ranges):
    lines = range(start, start + count)
    return any(first <= line <= last for line in lines for first, last in ranges)
