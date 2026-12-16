# Helper: journey.py

A Python 3.10+ helper that uses only the standard library. It reads files and
prints results. It writes nothing.

To use it, save the first code block below as `journey.py`. To test it, save
the second block as `test_journey.py` in the same folder and run
`python3 -I test_journey.py`.

Commands:

- `python3 -I journey.py check docs/JOURNEY-PLAN.md`
  Checks the Stages table of the progress file. Exit 0: valid. Exit 1: it
  prints one line per problem with the line number. Exit 2: the file or its
  Stages table cannot be read, and it says which.
- `python3 -I journey.py capacity --dau 4320 --actions 20 --record-bytes 2000 --retention-days 365`
  Prints average and peak requests per second and storage for the retention
  period. `--records-per-action` defaults to 1. Sizes use 1 KB = 1000 bytes.

```python
import argparse
import re
import sys
from pathlib import Path

PLAIN = {"done", "pending", "awaiting-evidence", "in-progress"}
WITH_REASON = {"deferred", "skipped"}
SECONDS_PER_DAY = 86400


def main(argv):
    parser = argparse.ArgumentParser(prog="journey.py")
    commands = parser.add_subparsers(dest="command", required=True)
    check = commands.add_parser("check")
    check.add_argument("path")
    load = commands.add_parser("capacity")
    load.add_argument("--dau", type=non_negative, required=True)
    load.add_argument("--actions", type=non_negative, required=True)
    load.add_argument("--record-bytes", type=non_negative, required=True)
    load.add_argument("--records-per-action", type=non_negative, default=1)
    load.add_argument("--retention-days", type=non_negative, required=True)
    args = parser.parse_args(argv)
    if args.command == "check":
        return run_check(args.path)
    return run_capacity(args)


def run_check(path):
    file = Path(path)
    try:
        lines = file.read_text(encoding="utf-8").splitlines()
    except (OSError, UnicodeDecodeError) as error:
        print(f"unreadable: {path}: {error}")
        return 2
    start, rows = find_stage_table(lines)
    if start is None:
        print("unreadable: no '## Stages' section")
        return 2
    if len(rows) < 2:
        print(f"unreadable: the Stages section after line {start} has no table")
        return 2
    problems, fatal = check_rows(rows)
    if fatal:
        print(f"unreadable: {fatal}")
        return 2
    for problem in problems:
        print(problem)
    if problems:
        return 1
    print("ok")
    return 0


def find_stage_table(lines):
    start = None
    for index, line in enumerate(lines):
        if re.match(r"^##\s+Stages\s*$", line):
            start = index + 1
            break
    if start is None:
        return None, []
    rows = []
    for index in range(start, len(lines)):
        line = lines[index]
        if line.startswith("## "):
            break
        if line.strip().startswith("|"):
            rows.append((index + 1, line))
    return start, rows


def check_rows(rows):
    problems = []
    header = split_row(rows[0][1])
    wanted = ["#", "Stage", "Gate", "Status"]
    if [cell.lower() for cell in header] != [cell.lower() for cell in wanted]:
        return None, f"line {rows[0][0]}: Stages header must be | # | Stage | Gate | Status |"
    seen = set()
    for number, line in rows[2:]:
        cells = split_row(line)
        if len(cells) != 4:
            problems.append(f"line {number}: expected 4 cells, found {len(cells)}")
            continue
        label, name, gate, status = cells
        if label in seen:
            problems.append(f"line {number}: stage {label} appears twice")
        seen.add(label)
        if gate not in {"yes", "no"}:
            problems.append(f"line {number}: Gate must be yes or no")
        problem = status_problem(status, gate)
        if problem:
            problems.append(f"line {number}: stage {label} ({name}): {problem}")
    for core in range(1, 11):
        if str(core) not in seen:
            problems.append(f"stage {core} has no row")
    return problems, None


def split_row(line):
    cells = line.strip().strip("|").split("|")
    return [cell.strip() for cell in cells]


def status_problem(status, gate):
    if status in PLAIN:
        return None
    word, colon, reason = status.partition(":")
    word = word.strip()
    if word not in WITH_REASON:
        return f"unknown status '{status}'"
    if not colon or not reason.strip():
        return f"status '{word}' needs a reason after a colon"
    if word == "skipped" and gate == "yes":
        return "a gate stage cannot be skipped"
    return None


def run_capacity(args):
    result = capacity(args.dau, args.actions, args.record_bytes,
                      args.records_per_action, args.retention_days)
    print(f"requests per day: {result['requests_per_day']}")
    print(f"average: {result['average_rps']:.2f} req/s")
    print(f"peak: {result['peak_low_rps']:.2f} to {result['peak_high_rps']:.2f} req/s")
    print(f"storage over {args.retention_days} days: {human_bytes(result['storage_bytes'])}")
    return 0


def capacity(dau, actions, record_bytes, records_per_action, retention_days):
    requests_per_day = dau * actions
    average = requests_per_day / SECONDS_PER_DAY
    storage = requests_per_day * records_per_action * record_bytes * retention_days
    return {
        "requests_per_day": requests_per_day,
        "average_rps": average,
        "peak_low_rps": average * 2,
        "peak_high_rps": average * 5,
        "storage_bytes": storage,
    }


def human_bytes(count):
    for unit in ["B", "KB", "MB", "GB", "TB", "PB"]:
        if count < 1000 or unit == "PB":
            return f"{count:.1f} {unit}"
        count /= 1000
    return f"{count:.1f} PB"


def non_negative(text):
    value = int(text)
    if value < 0:
        raise argparse.ArgumentTypeError("must be 0 or more")
    return value


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
```

```python
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).with_name("journey.py")

HEADER = "| # | Stage | Gate | Status |\n|---|---|---|---|\n"


class CheckTests(unittest.TestCase):
    def write(self, text):
        folder = tempfile.mkdtemp()
        path = Path(folder) / "JOURNEY-PLAN.md"
        path.write_text(text, encoding="utf-8")
        return str(path)

    def test_valid_plan_passes(self):
        code, out = run("check", self.write(plan(default_rows())))
        self.assertEqual(code, 0, out)

    def test_apple_stage_skipped_with_reason_passes(self):
        rows = default_rows()
        rows[7] = (8, "no", "skipped: no native Apple mobile client")
        code, out = run("check", self.write(plan(rows)))
        self.assertEqual(code, 0, out)

    def test_gate_stage_cannot_be_skipped(self):
        rows = default_rows()
        rows[0] = (1, "yes", "skipped: in a hurry")
        code, out = run("check", self.write(plan(rows)))
        self.assertEqual(code, 1)
        self.assertIn("gate stage cannot be skipped", out)

    def test_gate_stage_can_be_deferred(self):
        rows = default_rows()
        rows[0] = (1, "yes", "deferred: waiting for budget")
        code, out = run("check", self.write(plan(rows)))
        self.assertEqual(code, 0, out)

    def test_deferred_needs_reason(self):
        rows = default_rows()
        rows[4] = (5, "no", "deferred")
        code, out = run("check", self.write(plan(rows)))
        self.assertEqual(code, 1)
        self.assertIn("needs a reason", out)

    def test_two_statuses_in_one_cell_fail(self):
        rows = default_rows()
        rows[3] = (4, "no", "done in-progress")
        code, out = run("check", self.write(plan(rows)))
        self.assertEqual(code, 1)
        self.assertIn("unknown status", out)

    def test_missing_stage_row_fails(self):
        rows = default_rows()[:9]
        code, out = run("check", self.write(plan(rows)))
        self.assertEqual(code, 1)
        self.assertIn("stage 10 has no row", out)

    def test_missing_stages_section_is_unreadable(self):
        code, out = run("check", self.write("# Journey plan\n\n## Intake\n"))
        self.assertEqual(code, 2)
        self.assertIn("no '## Stages' section", out)

    def test_bad_header_is_unreadable(self):
        text = plan(default_rows()).replace("| Gate |", "| Kind |")
        code, out = run("check", self.write(text))
        self.assertEqual(code, 2)
        self.assertIn("header", out)

    def test_missing_file_is_unreadable(self):
        code, out = run("check", str(Path(tempfile.mkdtemp()) / "absent.md"))
        self.assertEqual(code, 2)


class CapacityTests(unittest.TestCase):
    def test_worked_example(self):
        code, out = run("capacity", "--dau", "4320", "--actions", "20",
                        "--record-bytes", "2000", "--retention-days", "365")
        self.assertEqual(code, 0)
        self.assertIn("requests per day: 86400", out)
        self.assertIn("average: 1.00 req/s", out)
        self.assertIn("peak: 2.00 to 5.00 req/s", out)
        self.assertIn("storage over 365 days: 63.1 GB", out)

    def test_records_per_action_multiplies_storage(self):
        code, out = run("capacity", "--dau", "1000", "--actions", "1",
                        "--record-bytes", "1000", "--records-per-action", "3",
                        "--retention-days", "1")
        self.assertEqual(code, 0)
        self.assertIn("storage over 1 days: 3.0 MB", out)

    def test_negative_input_is_refused(self):
        code, _ = run("capacity", "--dau", "-1", "--actions", "1",
                      "--record-bytes", "1", "--retention-days", "1")
        self.assertEqual(code, 2)


def run(*args):
    done = subprocess.run([sys.executable, "-I", str(SCRIPT), *args],
                          capture_output=True, text=True)
    return done.returncode, done.stdout


def plan(rows):
    body = "".join(f"| {n} | Stage {n} | {g} | {s} |\n" for n, g, s in rows)
    return "# Journey plan\n\n## Intake\n\n- Idea: x\n\n## Stages\n\n" + HEADER + body + "\n## Decisions\n"


def default_rows():
    rows = [(n, "no", "pending") for n in range(1, 11)]
    rows[0] = (1, "yes", "pending")
    rows[2] = (3, "yes", "pending")
    return rows


if __name__ == "__main__":
    unittest.main()
```
