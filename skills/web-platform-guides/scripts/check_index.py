import argparse
import re
import sys
from collections import Counter
from pathlib import Path

HEADING = re.compile(r"^## (\S+)\s*$")
ROW = re.compile(r"^\| `([^`]+)` \| (.+) \| `([^`]+)` \|$")


def lines_outside_code(path):
    in_code = False
    for line in path.read_text(encoding="utf-8").splitlines():
        if line.lstrip().startswith("```"):
            in_code = not in_code
        elif not in_code:
            yield line


def read_guides(path):
    guides = []
    for line in lines_outside_code(path):
        heading = HEADING.match(line)
        if heading:
            guides.append((heading.group(1), "", path.name))
        elif line.startswith("Use when:") and guides:
            guides[-1] = (guides[-1][0], line.removeprefix("Use when:").strip(), path.name)
    return guides


def read_index(path):
    return [row.groups() for row in map(ROW.match, lines_outside_code(path)) if row]


def read_see_also(path):
    for line in lines_outside_code(path):
        if line.startswith("See also:"):
            for item in line.removeprefix("See also:").split(","):
                yield item.strip(" `.")


def repeated(entries, place):
    counts = Counter(entry[0] for entry in entries)
    return [f"{guide}: {n} times in {place}" for guide, n in counts.items() if n > 1]


def disagreements(guides, index):
    in_files = {entry[0]: entry for entry in guides}
    in_index = {entry[0]: entry for entry in index}
    problems = [f"{g}: only in the category files" for g in in_files if g not in in_index]
    problems += [f"{g}: only in index.md" for g in in_index if g not in in_files]
    shared = in_files.keys() & in_index.keys()
    problems += [
        f"{g}: the row in index.md differs from the guide"
        for g in sorted(shared)
        if in_files[g] != in_index[g]
    ]
    return problems


def missing_see_also(files, guides):
    known = {entry[0] for entry in guides}
    return [
        f"{path.name}: See also id does not exist: {guide}"
        for path in files
        for guide in read_see_also(path)
        if guide not in known
    ]


def denied_text(root, deny):
    problems = []
    for path in sorted(root.rglob("*.md")):
        text = path.read_text(encoding="utf-8").lower()
        found = [name for name in deny if name.lower() in text]
        problems += [f"{path.relative_to(root)}: holds denied text: {name}" for name in found]
    return problems


def skill_names(root, paths):
    skills = sorted(path.parent.name for path in root.parent.glob("*/SKILL.md"))
    problems = []
    for path in paths:
        text = path.read_text(encoding="utf-8")
        found = [name for name in skills if f"`{name}`" in text]
        problems += [
            f"{path.relative_to(root)}: names a skill in backticks: {name}" for name in found
        ]
    return problems


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument("deny", nargs="*")
    args = parser.parse_args()

    index_path = args.root / "references" / "index.md"
    files = sorted(p for p in index_path.parent.glob("*.md") if p != index_path)
    guides = [guide for path in files for guide in read_guides(path)]
    index = read_index(index_path)

    problems = repeated(guides, "the category files") + repeated(index, "index.md")
    problems += disagreements(guides, index)
    problems += missing_see_also(files, guides)
    problems += denied_text(args.root, sorted({"npx", *args.deny}))
    problems += skill_names(args.root, [*files, index_path])
    if problems:
        print("\n".join(problems))
        return 1

    counts = Counter(entry[2] for entry in guides)
    for path in files:
        print(f"{path.name}: {counts[path.name]}")
    print(f"total: {len(guides)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
