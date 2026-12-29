#!/usr/bin/env python3
import argparse
import re
import sys

NUMBER = re.compile(r"(?<![\w.])[-+]?\d+(?:[.,]\d+)*(?:[eE][-+]?\d+)?%?(?![\w])")
LINE_NUMBER = re.compile(r"^\s*\d+[.)]\s*")


def main():
    parser = argparse.ArgumentParser(
        description="Diff the FAIL keys of 2 model outputs. Exit code 1 means a new key."
    )
    parser.add_argument("before")
    parser.add_argument("after")
    parser.add_argument(
        "--pattern",
        default=r"\bFAIL\b",
        help="regex that selects the lines; a (?P<key>...) group sets the key",
    )
    args = parser.parse_args()
    pattern = re.compile(args.pattern)
    before = keys(args.before, pattern)
    after = keys(args.after, pattern)
    new = sorted(after - before)
    cleared = sorted(before - after)
    print(f"before: {len(before)} keys, after: {len(after)} keys")
    print(f"new FAIL keys: {len(new)}")
    for key in new:
        print(f"  + {key}")
    print(f"cleared FAIL keys: {len(cleared)}")
    for key in cleared:
        print(f"  - {key}")
    return 1 if new else 0


def keys(path, pattern):
    with open(path, encoding="utf-8", errors="replace") as handle:
        matches = [(line, pattern.search(line)) for line in handle]
    return {" ".join(key_of(line, match).split()) for line, match in matches if match}


def key_of(line, match):
    if "key" in match.re.groupindex:
        return match.group("key")
    text = without_numbers(LINE_NUMBER.sub("", line[: match.start()]))
    return text if text.strip("# \t\r\n") else without_numbers(line)


def without_numbers(text):
    return NUMBER.sub("#", text)


if __name__ == "__main__":
    sys.exit(main())
