# Script: debt_docs.py

A small helper for the record files of this skill. It uses only the Python 3.10+
standard library. It has 3 commands:

- `churn [--top N]`: reads the output of
  `git log --since=<date> --name-only --format=` on standard input and prints
  `count<TAB>path`, most changed first. Use it to rank candidate modules.
- `plan-status <plan file>`: finds the stage table of `DEBT-PAYDOWN-PLAN.md`,
  prints `stage<TAB>status` for each row and a last line `next<TAB><stage>`
  (the first `in-progress` row, else the first `pending` row, else `none`).
  Exit code 2 when it finds no stage table or a status outside the allowed set.
  It never writes the file.
- `ensure <docs folder> <kind>`: `kind` is `plan`, `testing`, `debt`,
  `architecture` or `reliability`. When the file is absent, it creates it with
  every section heading and its empty table. When the file is present, it only
  appends the headings that are missing. It opens the file in append mode, so
  every byte that was there stays the same.

Save the first block as `debt_docs.py` and the second block as
`test_debt_docs.py` in one temporary folder. Run the tests with
`python3 -I test_debt_docs.py` (give the full path of the file).

```python
import argparse
import sys
from collections import Counter
from pathlib import Path

FILE_NAMES = {
    "plan": "DEBT-PAYDOWN-PLAN.md",
    "testing": "TESTING.md",
    "debt": "TECH-DEBT.md",
    "architecture": "ARCHITECTURE.md",
    "reliability": "RELIABILITY.md",
}

TITLES = {
    "plan": "Debt Paydown Plan",
    "testing": "Testing",
    "debt": "Tech Debt",
    "architecture": "Architecture",
    "reliability": "Reliability",
}


def table(*columns):
    head = "| " + " | ".join(columns) + " |\n"
    rule = "|" + "---|" * len(columns) + "\n"
    return head + rule


SECTIONS = {
    "plan": [
        ("Context", ""),
        ("Stage Status", table("Stage", "Status", "Method", "Output file", "Date")),
        ("Decisions", table("Date", "Stage", "Choice", "Reason")),
        ("Next Actions", ""),
    ],
    "testing": [
        ("Test Strategy", ""),
        ("Safety Net", table("Module", "Behavior covered", "Test file", "Coverage gap")),
        ("Coverage Backlog", ""),
        ("CI Gates", ""),
    ],
    "debt": [
        ("Debt Queue", table("Item", "Location", "Risk", "Type", "Effort", "Priority", "Owner", "Status")),
        ("Smell Table", table("Smell", "Location", "Refactoring", "Status")),
        ("Code Added Beside Old Code", table("New code", "Old host", "Reason", "Owner", "Priority")),
        ("Debt Budget Policy", ""),
        ("Conventions", ""),
    ],
    "architecture": [
        ("Layer Violations", table("Violation", "Location", "Fix", "Status")),
        ("Decision Log", table("Date", "Decision", "Rationale")),
        ("Context Map", ""),
        ("Domain Vocabulary", table("Term", "Meaning", "Old code name")),
    ],
    "reliability": [
        ("Outbound Call Audit", table("Dependency", "Breaker", "Timeout", "Own pool", "Retry and backoff", "Status")),
        ("Queries and Resource Use", ""),
        ("Health Checks and Metrics", ""),
        ("Deploy and Release", ""),
    ],
}

FIXED_STATUSES = {"done", "pending", "awaiting-evidence", "in-progress"}
REASON_PREFIXES = ("deferred:", "skipped:")


def status_ok(value):
    value = value.strip()
    if value in FIXED_STATUSES:
        return True
    for prefix in REASON_PREFIXES:
        if value.startswith(prefix) and value[len(prefix):].strip():
            return True
    return False


def cells(line):
    return [cell.strip() for cell in line.strip().strip("|").split("|")]


def cell(row, index):
    return row[index] if index < len(row) else ""


def stage_rows(text):
    lines = text.splitlines()
    for number, line in enumerate(lines):
        if not line.lstrip().startswith("|"):
            continue
        head = [name.lower() for name in cells(line)]
        if "stage" not in head or "status" not in head:
            continue
        stage_at, status_at = head.index("stage"), head.index("status")
        rows = []
        for row in lines[number + 2:]:
            if not row.lstrip().startswith("|"):
                break
            values = cells(row)
            rows.append((cell(values, stage_at), cell(values, status_at)))
        return rows
    return []


def churn(args):
    counts = Counter(line.strip() for line in sys.stdin if line.strip())
    for path, count in counts.most_common(args.top):
        print(f"{count}\t{path}")
    return 0


def plan_status(args):
    path = Path(args.plan)
    rows = stage_rows(path.read_bytes().decode("utf-8"))
    if not rows:
        print(f"no stage table found in {path}", file=sys.stderr)
        return 2
    for stage, status in rows:
        print(f"{stage}\t{status}")
    invalid = [(stage, status) for stage, status in rows if not status_ok(status)]
    for stage, status in invalid:
        print(f"invalid status for {stage}: {status!r}", file=sys.stderr)
    if invalid:
        return 2
    upcoming = [stage for stage, status in rows if status == "in-progress"]
    upcoming += [stage for stage, status in rows if status == "pending"]
    print(f"next\t{upcoming[0] if upcoming else 'none'}")
    return 0


def section_block(heading, skeleton):
    return f"\n## {heading}\n\n{skeleton}"


def ensure(args):
    target = Path(args.folder) / FILE_NAMES[args.kind]
    sections = SECTIONS[args.kind]
    if not target.exists():
        body = f"# {TITLES[args.kind]}\n"
        body += "".join(section_block(heading, skeleton) for heading, skeleton in sections)
        with open(target, "w", encoding="utf-8", newline="") as handle:
            handle.write(body)
        print(f"created\t{target}")
        return 0
    text = target.read_bytes().decode("utf-8")
    present = {line.strip() for line in text.splitlines()}
    missing = [(heading, skeleton) for heading, skeleton in sections if f"## {heading}" not in present]
    if not missing:
        print(f"complete\t{target}")
        return 0
    addition = "" if text.endswith("\n") else "\n"
    addition += "".join(section_block(heading, skeleton) for heading, skeleton in missing)
    with open(target, "a", encoding="utf-8", newline="") as handle:
        handle.write(addition)
    for heading, _ in missing:
        print(f"added\t{heading}")
    return 0


def main(argv=None):
    parser = argparse.ArgumentParser(prog="debt_docs")
    commands = parser.add_subparsers(dest="command", required=True)
    churn_cmd = commands.add_parser("churn")
    churn_cmd.add_argument("--top", type=int, default=20)
    churn_cmd.set_defaults(run=churn)
    status_cmd = commands.add_parser("plan-status")
    status_cmd.add_argument("plan")
    status_cmd.set_defaults(run=plan_status)
    ensure_cmd = commands.add_parser("ensure")
    ensure_cmd.add_argument("folder")
    ensure_cmd.add_argument("kind", choices=sorted(FILE_NAMES))
    ensure_cmd.set_defaults(run=ensure)
    args = parser.parse_args(argv)
    return args.run(args)


if __name__ == "__main__":
    sys.exit(main())
```

```python
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / "debt_docs.py"


def run(*args, stdin=""):
    return subprocess.run(
        [sys.executable, "-I", str(SCRIPT), *args],
        input=stdin,
        capture_output=True,
        text=True,
    )


PLAN = """# Debt Paydown Plan

## Stage Status

| Stage | Method | Status | Output file | Date |
|---|---|---|---|---|
| 1 | Test safety net | done | TESTING.md | 2026-12-01 |
| 2 | Named restructuring | in-progress | TECH-DEBT.md | 2026-12-05 |
| 3 | Readability | pending | TECH-DEBT.md | |
| 4 | Complexity | deferred: after stage 3 | TECH-DEBT.md | |

## Decisions

| Date | Stage | Decision | Rationale |
|---|---|---|---|
"""


class DebtDocsTest(unittest.TestCase):
    def setUp(self):
        self.folder = Path(tempfile.mkdtemp())

    def test_churn_ranks_most_changed_first(self):
        log = "src/tax.py\nsrc/bill.py\n\nsrc/tax.py\nsrc/tax.py\nsrc/bill.py\nsrc/mail.py\n"
        result = run("churn", "--top", "2", stdin=log)
        self.assertEqual(result.returncode, 0)
        self.assertEqual(result.stdout.splitlines(), ["3\tsrc/tax.py", "2\tsrc/bill.py"])

    def test_plan_status_lists_rows_and_next_stage(self):
        plan = self.folder / "DEBT-PAYDOWN-PLAN.md"
        plan.write_text(PLAN, encoding="utf-8")
        before = plan.read_bytes()
        result = run("plan-status", str(plan))
        self.assertEqual(result.returncode, 0, result.stderr)
        lines = result.stdout.splitlines()
        self.assertEqual(lines[0], "1\tdone")
        self.assertEqual(lines[3], "4\tdeferred: after stage 3")
        self.assertEqual(lines[-1], "next\t2")
        self.assertEqual(plan.read_bytes(), before)

    def test_plan_status_rejects_reasonless_skip(self):
        plan = self.folder / "DEBT-PAYDOWN-PLAN.md"
        plan.write_text(PLAN.replace("pending", "skipped:"), encoding="utf-8")
        result = run("plan-status", str(plan))
        self.assertEqual(result.returncode, 2)
        self.assertIn("invalid status for 3", result.stderr)

    def test_plan_status_reports_missing_table_without_writing(self):
        plan = self.folder / "DEBT-PAYDOWN-PLAN.md"
        plan.write_text("# Plan\n\nfree text only\n", encoding="utf-8")
        before = plan.read_bytes()
        result = run("plan-status", str(plan))
        self.assertEqual(result.returncode, 2)
        self.assertIn("no stage table", result.stderr)
        self.assertEqual(plan.read_bytes(), before)

    def test_ensure_creates_every_heading(self):
        result = run("ensure", str(self.folder), "reliability")
        self.assertEqual(result.returncode, 0, result.stderr)
        text = (self.folder / "RELIABILITY.md").read_text(encoding="utf-8")
        for heading in ("Deploy and Release", "Outbound Call Audit",
                        "Queries and Resource Use", "Health Checks and Metrics"):
            self.assertIn(f"## {heading}\n", text)

    def test_ensure_keeps_foreign_section_bytes(self):
        debt = self.folder / "TECH-DEBT.md"
        original = (
            "# Tech Debt\r\n\r\n## Vendor Notes\r\n\r\nWritten by a person.  \r\n\r\n"
            "## Debt Queue\r\n\r\n| Item | Location |\r\n|---|---|\r\n| rounding | invoice.py |"
        ).encode("utf-8")
        debt.write_bytes(original)
        result = run("ensure", str(self.folder), "debt")
        self.assertEqual(result.returncode, 0, result.stderr)
        after = debt.read_bytes()
        self.assertTrue(after.startswith(original))
        self.assertNotIn("added\tDebt Queue", result.stdout)
        self.assertIn("added\tSmell Table", result.stdout)
        self.assertIn(b"## Conventions\n", after)

    def test_ensure_is_a_no_op_on_a_complete_file(self):
        run("ensure", str(self.folder), "plan")
        plan = self.folder / "DEBT-PAYDOWN-PLAN.md"
        before = plan.read_bytes()
        result = run("ensure", str(self.folder), "plan")
        self.assertTrue(result.stdout.startswith("complete"))
        self.assertEqual(plan.read_bytes(), before)


if __name__ == "__main__":
    unittest.main()
```
