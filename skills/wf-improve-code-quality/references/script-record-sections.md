# script: record-sections

Keeps record files in shape without touching what others wrote. Python 3.10
or newer, standard library only. The kind of record comes from the file
name, so the file must have one of the names in `references/records.md`.

Copy the first `python` block to a temporary file, for example
`record_sections.py`, and run one command:

- `python3 record_sections.py ensure <file>`: if the file is missing, create
  it with every section heading and its table header. If it exists, change
  nothing and list the sections it lacks.
- `python3 record_sections.py ensure <file> --section "<heading>"` (repeat
  `--section` as needed): if the file exists and lacks a named section, add
  that section at the end. Nothing else in the file changes.
- `python3 record_sections.py stages <plan file>`: list the rows of
  `Stage status` and check them: exactly 1 row for each core stage 1 to 9,
  at most 1 row for the optional stage (its Stage cell starts with `opt`),
  every column filled, and an allowed status in each row.

Output is JSON. Exit codes: `0` success, `1` a row fails a check (it is
listed under `invalid`, `missing`, `duplicate`, `unknown` or `incomplete`),
`2` bad input (unknown file name, unknown section, missing plan file, or a
plan with no stage rows under the columns Stage, Method, Status, Record and
Date).

When `stages` exits with `2` on a plan that exists, show the requester what
the file holds and ask how to go on. Do not rewrite it.

```python
import argparse
import json
import os
import re
import sys
from collections import Counter

PLAN = [
    ("Context", ""),
    ("Stage status", "| Stage | Method | Status | Record | Date |\n| --- | --- | --- | --- | --- |\n"),
    ("Decisions", "| Date | Stage | Choice | Reason |\n| --- | --- | --- | --- |\n"),
    ("Next actions", ""),
]

SKELETONS = {
    "IMPROVE-CODE-QUALITY-PLAN.md": ("Improve code quality plan", PLAN),
    "TESTING.md": ("Testing", [
        ("Testing approach", ""),
        ("Safety net map", "| Module | Behavior pinned | Test file | Open gap |\n| --- | --- | --- | --- |\n"),
        ("Characterization backlog", ""),
        ("CI gates", ""),
    ]),
    "TECH-DEBT.md": ("Tech debt record", [
        ("Debt ledger", "| Item | Location | Risk | Type | Effort | Priority | Owner | Status |\n"
                        "| --- | --- | --- | --- | --- | --- | --- | --- |\n"),
        ("Smell inventory", "| Smell | Refactoring | Location | Status |\n| --- | --- | --- | --- |\n"),
        ("Code added beside untested code", "| New code | Untested host | Reason | Plan to pin |\n| --- | --- | --- | --- |\n"),
        ("Debt budget and fix-now policy", ""),
        ("Adopted conventions", ""),
    ]),
    "ARCHITECTURE.md": ("Architecture", [
        ("Layer map and violations", "| Violation | Location | Fix | Status |\n| --- | --- | --- | --- |\n"),
        ("Decision log", ""),
        ("System context and load", ""),
        ("Data and storage decisions", ""),
        ("Bounded contexts", ""),
        ("Domain glossary", "| Term | Meaning | Code name |\n| --- | --- | --- |\n"),
    ]),
    "RELIABILITY.md": ("Reliability record", [
        ("Integration point audit", "| Dependency | Timeout | Breaker | Own pool | Retry and backoff | Status |\n"
                                    "| --- | --- | --- | --- | --- | --- |\n"),
        ("Queries and resource use", ""),
        ("Health checks and metrics", ""),
        ("Deploy versus release", ""),
    ]),
}

FIXED_STATUSES = {"done", "pending", "awaiting-evidence", "in-progress"}
REASON_STATUS = re.compile(r"^(deferred|skipped): \S.*$")
CORE_STAGES = range(1, 10)
COLUMNS = ["stage", "method", "status", "record", "date"]
STAGE_ID = re.compile(r"^(\d+|opt)\b", re.I)
HEADING = re.compile(r"^##\s+(.+?)\s*#*\s*$")


def norm(text):
    return " ".join(text.lower().split())


def section_block(heading, header):
    return "## " + heading + "\n\n" + header


def full_skeleton(kind):
    title, sections = SKELETONS[kind]
    parts = ["# " + title + "\n"]
    for heading, header in sections:
        parts.append(section_block(heading, header))
    return "\n".join(parts)


def present_headings(text):
    found = set()
    for line in text.splitlines():
        match = HEADING.match(line)
        if match:
            found.add(norm(match.group(1)))
    return found


def ensure(path, wanted):
    kind = os.path.basename(path)
    if kind not in SKELETONS:
        return 2, {"error": "unknown record file name: " + kind}
    sections = SKELETONS[kind][1]
    known = {norm(h): (h, body) for h, body in sections}
    for name in wanted:
        if norm(name) not in known:
            return 2, {"error": "unknown section for " + kind + ": " + name}
    if not os.path.exists(path):
        with open(path, "w", encoding="utf-8", newline="") as handle:
            handle.write(full_skeleton(kind))
        return 0, {"file": path, "created": True, "added": [h for h, _ in sections], "missing": []}
    with open(path, encoding="utf-8", newline="") as handle:
        text = handle.read()
    have = present_headings(text)
    missing = [h for h, _ in sections if norm(h) not in have]
    to_add = [known[norm(n)] for n in wanted if norm(n) not in have]
    added = []
    if to_add:
        tail = "" if text.endswith("\n") or text == "" else "\n"
        blocks = [section_block(h, body) for h, body in to_add]
        with open(path, "a", encoding="utf-8", newline="") as handle:
            handle.write(tail + "\n" + "\n".join(blocks))
        added = [h for h, _ in to_add]
    still = [h for h in missing if h not in added]
    return 0, {"file": path, "created": False, "added": added, "missing": still}


def split_row(line):
    cells = line.strip().strip("|").split("|")
    return [c.strip() for c in cells]


def stage_rows(text):
    rows = []
    inside = False
    columns = None
    for line in text.splitlines():
        match = HEADING.match(line)
        if match:
            inside = norm(match.group(1)) == "stage status"
            columns = None
            continue
        if not inside or not line.strip().startswith("|"):
            continue
        cells = split_row(line)
        if columns is None:
            columns = [norm(c) for c in cells]
            continue
        if all(re.fullmatch(r":?-+:?", c) for c in cells if c):
            continue
        rows.append(dict(zip(columns, cells)))
    return rows


def status_ok(value):
    return value in FIXED_STATUSES or bool(REASON_STATUS.match(value))


def stage_id(cell):
    match = STAGE_ID.match(cell)
    if not match:
        return None
    key = match.group(1).lower()
    return key if key == "opt" else int(key)


def known_id(value):
    return value == "opt" or value in CORE_STAGES


def coverage(rows):
    ids = [stage_id(r.get("stage", "")) for r in rows]
    counts = Counter(i for i in ids if known_id(i))
    return {
        "missing": [n for n in CORE_STAGES if n not in counts],
        "duplicate": [i for i, n in counts.items() if n > 1],
        "unknown": [r.get("stage", "") for r, i in zip(rows, ids) if not known_id(i)],
        "incomplete": [r.get("stage", "") for r in rows if not all(r.get(c) for c in COLUMNS)],
    }


def stages(path):
    if not os.path.exists(path):
        return 2, {"error": "plan file not found: " + path}
    with open(path, encoding="utf-8") as handle:
        rows = stage_rows(handle.read())
    if not rows or any(c not in rows[0] for c in COLUMNS):
        return 2, {"error": "no stage rows with Stage, Method, Status, Record and Date columns found"}
    listed = [{"stage": r.get("stage", ""), "status": r.get("status", "")} for r in rows]
    report = {"stages": listed, "invalid": [r for r in listed if not status_ok(r["status"])]}
    report.update(coverage(rows))
    failed = any(report[k] for k in ("invalid", "missing", "duplicate", "unknown", "incomplete"))
    return (1 if failed else 0), report


def main(argv):
    parser = argparse.ArgumentParser(description="Record file sections")
    sub = parser.add_subparsers(dest="command", required=True)
    p_ensure = sub.add_parser("ensure")
    p_ensure.add_argument("file")
    p_ensure.add_argument("--section", action="append", default=[])
    p_stages = sub.add_parser("stages")
    p_stages.add_argument("file")
    args = parser.parse_args(argv)
    if args.command == "ensure":
        code, result = ensure(args.file, args.section)
    else:
        code, result = stages(args.file)
    print(json.dumps(result, indent=2))
    return code


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
```

## Test

The second `python` block is the test. It reads this file, writes the first
block to a temporary file, loads it, and runs it against files in a temporary folder. Run it from the
folder that holds the skill folder:

```sh
python3 -I -c "import os,re,runpy,sys,tempfile;p=sys.argv[1];b=re.findall(r'\`{3}python\n(.*?)\`{3}',open(p).read(),re.S);t=os.path.join(tempfile.mkdtemp(),'test.py');open(t,'w').write(b[1]);runpy.run_path(t,init_globals={'MD':p},run_name='__main__')" wf-improve-code-quality/references/script-record-sections.md
```

```python
import contextlib
import io
import os
import re
import runpy
import tempfile

blocks = re.findall(r"`{3}python\n(.*?)`{3}", open(MD).read(), re.S)
module_path = os.path.join(tempfile.mkdtemp(), "record_sections.py")
with open(module_path, "w", encoding="utf-8") as handle:
    handle.write(blocks[0])
ns = runpy.run_path(module_path, run_name="record_sections")
ensure = ns["ensure"]
stages = ns["stages"]

with tempfile.TemporaryDirectory() as tmp:
    debt = os.path.join(tmp, "TECH-DEBT.md")
    code, r = ensure(debt, [])
    assert code == 0 and r["created"], r
    text = open(debt).read()
    for heading in ["Debt ledger", "Smell inventory", "Code added beside untested code",
                    "Debt budget and fix-now policy", "Adopted conventions"]:
        assert "## " + heading + "\n" in text, heading

    other = os.path.join(tmp, "sub")
    os.mkdir(other)
    debt2 = os.path.join(other, "TECH-DEBT.md")
    original = (
        "# Debt\n\n"
        "## Debt ledger\n\n"
        "| Item | Location | Risk | Type | Effort | Priority | Status |\n"
        "| --- | --- | --- | --- | --- | --- | --- |\n"
        "| Old cache hack (from a teammate) | cache.py | high | hack | S | P1 | open |\n\n"
        "## Team notes\n\n"
        "Written by a person. Keep me.\r\n"
    )
    with open(debt2, "w", newline="") as handle:
        handle.write(original)
    code, r = ensure(debt2, [])
    assert code == 0 and r["added"] == [], r
    assert "Smell inventory" in r["missing"], r
    assert open(debt2, newline="").read() == original
    code, r = ensure(debt2, ["smell inventory"])
    assert code == 0 and r["added"] == ["Smell inventory"], r
    after = open(debt2, newline="").read()
    assert after.startswith(original), "existing bytes changed"
    assert after.count("## Smell inventory") == 1
    code, r = ensure(debt2, ["Smell inventory"])
    assert r["added"] == [], r
    assert open(debt2, newline="").read() == after

    code, r = ensure(os.path.join(tmp, "NOTES.md"), [])
    assert code == 2, r
    code, r = ensure(debt2, ["No such section"])
    assert code == 2, r

    head = "# Plan\n\n## Stage status\n\n| Stage | Method | Status | Record | Date |\n| --- | --- | --- | --- | --- |\n"
    statuses = ["done", "done", "in-progress", "pending", "pending", "pending",
                "pending", "skipped: 30 users", "pending"]
    rows = ["| {} Stage | Method | {} | ARCHITECTURE.md | 2026-12-01 |\n".format(n, s)
            for n, s in enumerate(statuses, start=1)]
    optional = "| opt Domain language | Domain | pending | ARCHITECTURE.md | 2026-12-06 |\n"
    decisions = "\n## Decisions\n\n| Date | Stage | Decision | Rationale |\n| --- | --- | --- | --- |\n"

    def write_plan(path, body):
        with io.open(path, "w", encoding="utf-8") as handle:
            handle.write(head + body + decisions)

    plan = "{}/IMPROVE-CODE-QUALITY-PLAN.md".format(tmp)
    write_plan(plan, "".join(rows) + optional)
    code, r = stages(plan)
    assert code == 0, r
    assert [s["status"] for s in r["stages"]] == statuses + ["pending"], r

    write_plan(plan, rows[0])
    code, r = stages(plan)
    assert code == 1 and r["missing"] == [2, 3, 4, 5, 6, 7, 8, 9], r

    write_plan(plan, "".join(rows) + rows[2])
    code, r = stages(plan)
    assert code == 1 and r["duplicate"] == [3], r

    write_plan(plan, "".join(rows) + optional + optional)
    code, r = stages(plan)
    assert code == 1 and r["duplicate"] == ["opt"], r

    write_plan(plan, "".join(rows) + "| 12 Extra | Method | done | X.md | 2026-12-01 |\n")
    code, r = stages(plan)
    assert code == 1 and r["unknown"] == ["12 Extra"], r

    write_plan(plan, "".join(rows[:3]) + "| 4 Module consolidation | Complexity | done |\n" + "".join(rows[4:]))
    code, r = stages(plan)
    assert code == 1 and r["incomplete"] == ["4 Module consolidation"], r

    write_plan(plan, "".join(rows[:3]) + rows[3].replace("pending", "skipped") + "".join(rows[4:]))
    code, r = stages(plan)
    assert code == 1 and r["invalid"] == [{"stage": "4 Stage", "status": "skipped"}], r

    with io.open(plan, "w", encoding="utf-8") as handle:
        handle.write("# Plan\n\n## Stage status\n\n| Stage | Status |\n| --- | --- |\n| 1 | done |\n")
    code, r = stages(plan)
    assert code == 2, r

    broken = "{}/IMPROVE-CODE-QUALITY-PLAN.md".format(other)
    with io.open(broken, "w", encoding="utf-8") as handle:
        handle.write("# Plan\n\nstage 1 is done, stage 2 is next\n")
    code, r = stages(broken)
    assert code == 2, r
    assert open(broken).read() == "# Plan\n\nstage 1 is done, stage 2 is next\n"

    code, r = stages(os.path.join(tmp, "missing.md"))
    assert code == 2, r

    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        code = ns["main"](["ensure", os.path.join(tmp, "RELIABILITY.md")])
    assert code == 0 and '"created": true' in out.getvalue()

print("record-sections: all tests pass")
```
