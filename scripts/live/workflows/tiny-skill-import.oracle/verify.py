import json
import re
import sys
from pathlib import Path

SHORTEST_LINE = 8


def in_catalog(skill):
    return 0 if skill in [entry["name"] for entry in json.load(sys.stdin)["skills"]] else 1


def digest():
    print(json.load(sys.stdin)["content_digest"])
    return 0


def copied_lines(source, skill):
    product = f" {' '.join(words(text_of(skill)))} "
    copied = [line.strip() for line in text_of(source).splitlines() if is_copied(words(line), product)]
    print(f"this line of the source is in {skill}: {copied[0]}" if copied else "", end="")
    return 0


def is_copied(wanted, product):
    return len(wanted) >= SHORTEST_LINE and f" {' '.join(wanted)} " in product


def text_of(folder):
    files = sorted(path for path in Path(folder).rglob("*") if path.is_file())
    return "\n".join(path.read_text(encoding="utf-8", errors="replace") for path in files)


def words(text):
    return re.findall(r"\w+", text.lower())


CHECKS = {"in-catalog": in_catalog, "digest": digest, "copied-lines": copied_lines}

if __name__ == "__main__":
    sys.exit(CHECKS[sys.argv[1]](*sys.argv[2:]))
