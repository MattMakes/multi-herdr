#!/usr/bin/env python3
import argparse
import re
import sys
from pathlib import Path

NUMBER = re.compile(r"(?<![\w.])[-+]?\d+(?:[.,]\d+)*(?:[eE][-+]?\d+)?%?(?![\w])")
LINE_NUMBER = re.compile(r"^\s*\d+[.)]\s*")


def main():
    args = parse_args()
    before = keys(args.before, args.pattern)
    after = keys(args.after, args.pattern)
    print(f"before: {len(before)} keys, after: {len(after)} keys")
    print_keys("new", "+", after - before)
    print_keys("cleared", "-", before - after)
    return 1 if after - before else 0


def parse_args():
    parser = argparse.ArgumentParser(
        description="Diff the FAIL keys of 2 model outputs. Exit code 1 means a new key."
    )
    parser.add_argument("before")
    parser.add_argument("after")
    parser.add_argument(
        "--pattern",
        type=re.compile,
        default=r"\bFAIL\b",
        help="regex that selects the lines; a (?P<key>...) group sets the key",
    )
    return parser.parse_args()


def keys(path, pattern):
    lines = Path(path).read_text(encoding="utf-8", errors="replace").split("\n")
    matches = filter(None, map(pattern.search, lines))
    return {" ".join(key_of(match).split()) for match in matches}


def key_of(match):
    if "key" in match.re.groupindex:
        return match.group("key")
    text = without_numbers(LINE_NUMBER.sub("", match.string[: match.start()]))
    return text if text.strip("# \t\r") else without_numbers(match.string)


def without_numbers(text):
    return NUMBER.sub("#", text)


def print_keys(label, sign, found):
    lines = [f"  {sign} {key}" for key in sorted(found)]
    print(f"{label} FAIL keys: {len(found)}", *lines, sep="\n")


if __name__ == "__main__":
    sys.exit(main())
