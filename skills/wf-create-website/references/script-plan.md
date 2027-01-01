# Plan checker

This file is for the user. As the agent, you do not need to read past this
paragraph, and you never run the script. Offer it when the user wants to
check the plan without you: the user then follows the steps below.

An optional helper for step 0 that the user runs by hand. It uses only the `python3` standard library
(3.10 or later). It reads files and never writes them, except `init`, which
prints to standard output.

Save the first code block as `plan.py`.

- `python3 plan.py init` writes a fresh plan file to stdout, every stage marked `pending`.
- `python3 plan.py check docs/CREATE-WEBSITE-PLAN.md` reads the plan, checks
  the stage table, and prints a short status. The project root is the parent
  of the `docs/` folder that holds the plan.

Exit codes: `0` the plan is valid, `1` the plan has problems, `2` wrong
usage or an unreadable file.

Problems that `check` reports:

- a core stage is missing or out of order
- a status that is not one of the 6 allowed values
- a `deferred:` or `skipped:` status with no reason
- stage 6 or stage 10 with a `skipped:` status
- a stage that is `done` but names no document, or one of whose documents
  does not exist. The documents of a core stage are the ones its method
  writes, also when the Document cell is blank. Ask the user whether to
  rebuild a missing one from its skeleton.

```python
import re
import sys
from pathlib import Path

STAGES = [
    ("1. Audience and goal", "segment scoring and page jobs", ("docs/MARKETING.md", "docs/CUSTOMER.md")),
    ("2. Core message", "visitor-centered narrative", ("docs/POSITIONING.md", "docs/WEBSITE.md")),
    ("3. Memorability", "six-factor recall check", ("docs/POSITIONING.md",)),
    ("4. Visual direction", "strongest-screen-first art direction", ("docs/DESIGN.md",)),
    ("5. Typography", "type pairing and scale", ("docs/DESIGN.md",)),
    ("6. Design system", "tokens and components", ("docs/DESIGN.md",)),
    ("7. Usability", "heuristic audit", ("docs/DESIGN.md",)),
    ("8. Conversion", "objection table and proof ranking", ("docs/WEBSITE.md", "docs/EXPERIMENTS.md")),
    ("9. Lead quiz", "scored quiz funnel", ("docs/WEBSITE.md", "docs/MARKETING.md")),
    ("10. Launch review", "first-visit gate review", ("docs/WEBSITE.md",)),
]
DECLARED = {name: docs for name, _, docs in STAGES}
GATE = "10. Launch review"
NEVER_SKIPPED = {"6. Design system", GATE}
PLAIN = {"done", "pending", "awaiting-evidence", "in-progress"}
WITH_REASON = re.compile(r"^(deferred|skipped):\s*(.*)$")

INTAKE = [
    "Offer and buyer",
    "Earlier positioning or customer documents",
    "Conversion goal",
    "Scope (landing page or multi-page site)",
    "Tech stack and code location",
    "Real proof available",
    "Importance of visual craft",
]


def main(argv):
    if len(argv) == 2 and argv[1] == "init":
        sys.stdout.write(render_plan())
        return 0
    if len(argv) == 3 and argv[1] == "check":
        return check(Path(argv[2]))
    print("usage: plan.py init | plan.py check <plan file>", file=sys.stderr)
    return 2


def check(path):
    try:
        text = path.read_text(encoding="utf-8")
    except OSError as error:
        print(f"error: cannot read {path}: {error}", file=sys.stderr)
        return 2
    rows = parse_rows(section_lines(text, "Stage status"))
    problems = order_problems(rows)
    problems += [p for p in (status_problem(row) for row in rows) if p]
    problems += missing_documents(rows, path.resolve().parent.parent)
    for line in summarize(rows):
        print(line)
    for problem in problems:
        print("problem: " + problem)
    return 1 if problems else 0


def section_lines(text, heading):
    inside = False
    found = []
    for line in text.splitlines():
        if line.startswith("## "):
            inside = line[3:].strip().lower() == heading.lower()
            continue
        if inside:
            found.append(line)
    return found


def parse_rows(lines):
    rows = []
    for line in lines:
        line = line.strip()
        if not line.startswith("|"):
            continue
        cells = [cell.strip() for cell in line.strip("|").split("|")]
        if cells[0].lower() == "stage" or set(cells[0]) <= set("-: "):
            continue
        while len(cells) < 5:
            cells.append("")
        rows.append({"stage": cells[0], "status": cells[2], "document": cells[3]})
    return rows


def status_problem(row):
    status = row["status"]
    if status in PLAIN:
        return None
    match = WITH_REASON.match(status)
    if not match:
        return f"{row['stage']}: unknown status '{status}'"
    if not match.group(2).strip():
        return f"{row['stage']}: '{match.group(1)}' needs a reason"
    if match.group(1) == "skipped" and row["stage"] == GATE:
        return f"{row['stage']}: the gate stage cannot be skipped, postpone it"
    if match.group(1) == "skipped" and row["stage"] in NEVER_SKIPPED:
        return f"{row['stage']}: this stage cannot be skipped, postpone it"
    return None


def order_problems(rows):
    core = [row["stage"] for row in rows if not row["stage"].lower().startswith("optional:")]
    expected = [name for name, _, _ in STAGES]
    if core == expected:
        return []
    missing = [name for name in expected if name not in core]
    if missing:
        return [f"missing stage: {name}" for name in missing]
    return ["core stages are not in the fixed order"]


def missing_documents(rows, root):
    problems = []
    for row in rows:
        if row["status"] != "done":
            continue
        named = [doc.strip() for doc in row["document"].split(",") if doc.strip()]
        docs = list(DECLARED.get(row["stage"], ())) + [d for d in named if d not in DECLARED.get(row["stage"], ())]
        if not docs:
            problems.append(f"{row['stage']}: the done stage names no document")
        problems += [f"{row['stage']}: document {doc} is missing" for doc in docs if not (root / doc).is_file()]
    return problems


def summarize(rows):
    counts = {}
    for row in rows:
        key = row["status"].split(":")[0]
        counts[key] = counts.get(key, 0) + 1
    order = ["done", "in-progress", "awaiting-evidence", "pending", "deferred", "skipped"]
    parts = [f"{key} {counts[key]}" for key in order if key in counts]
    out = ["stages: " + ", ".join(parts)]
    current = [row["stage"] for row in rows if row["status"] == "in-progress"]
    if current:
        out.append("in progress: " + "; ".join(current))
    upcoming = [row["stage"] for row in rows if row["status"] == "pending"]
    if upcoming:
        out.append("next pending: " + upcoming[0])
    return out


def render_plan():
    lines = ["# Create website plan", "", "## Intake context", ""]
    lines += [f"- {item}:" for item in INTAKE]
    lines += ["", "## Stage status", ""]
    lines.append("| Stage | Method | Status | Document | Date |")
    lines.append("|-------|--------|--------|----------|------|")
    for name, method, docs in STAGES:
        lines.append(f"| {name} | {method} | pending | {', '.join(docs)} | |")
    lines += ["", "## Decision log", ""]
    lines.append("| Date | Stage | Decision | Reason |")
    lines.append("|------|-------|----------|--------|")
    lines += ["", "## Next actions", "", "- [ ]", ""]
    return "\n".join(lines)


if __name__ == "__main__":
    sys.exit(main(sys.argv))
```

## Test

Save the second code block as `test_plan.py` next to `plan.py`, then run
`python3 test_plan.py`. It creates its files in a temporary folder.

```python
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / "plan.py"


class PlanCheckerTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        (self.root / "docs").mkdir()
        self.plan = self.root / "docs" / "CREATE-WEBSITE-PLAN.md"
        code, text = run("init")
        self.assertEqual(code, 0)
        self.fresh = text

    def tearDown(self):
        self.tmp.cleanup()

    def write(self, text):
        self.plan.write_text(text, encoding="utf-8")

    def set_status(self, stage, status):
        old = next(line for line in self.fresh.splitlines() if line.startswith(f"| {stage} |"))
        cells = old.split("|")
        cells[3] = f" {status} "
        self.fresh = self.fresh.replace(old, "|".join(cells))

    def test_init_has_ten_pending_stages(self):
        self.write(self.fresh)
        code, out = run("check", str(self.plan))
        self.assertEqual(code, 0)
        self.assertIn("stages: pending 10", out)
        self.assertIn("next pending: 1. Audience and goal", out)
        for heading in ("## Intake context", "## Decision log", "## Next actions"):
            self.assertIn(heading, self.fresh)

    def test_resume_summary(self):
        for stage in ("1. Audience and goal", "2. Core message", "3. Memorability"):
            self.set_status(stage, "done")
        self.set_status("4. Visual direction", "in-progress")
        for name in ("MARKETING", "CUSTOMER", "POSITIONING", "WEBSITE"):
            (self.root / "docs" / f"{name}.md").write_text(f"# {name}\n")
        self.write(self.fresh)
        code, out = run("check", str(self.plan))
        self.assertEqual(code, 0, out)
        self.assertIn("done 3", out)
        self.assertIn("in progress: 4. Visual direction", out)
        self.assertNotIn("problem:", out)

    def test_missing_document_is_a_problem(self):
        self.set_status("1. Audience and goal", "done")
        self.write(self.fresh)
        code, out = run("check", str(self.plan))
        self.assertEqual(code, 1)
        self.assertIn("problem: 1. Audience and goal: document docs/MARKETING.md is missing", out)

    def test_second_declared_document_is_required(self):
        self.set_status("1. Audience and goal", "done")
        (self.root / "docs" / "MARKETING.md").write_text("# Marketing\n")
        self.write(self.fresh)
        code, out = run("check", str(self.plan))
        self.assertEqual(code, 1)
        self.assertIn("document docs/CUSTOMER.md is missing", out)

    def test_blank_document_cell_still_checks_declared_outputs(self):
        self.set_status("3. Memorability", "done")
        old = next(line for line in self.fresh.splitlines() if line.startswith("| 3. Memorability |"))
        cells = old.split("|")
        cells[4] = " "
        self.write(self.fresh.replace(old, "|".join(cells)))
        code, out = run("check", str(self.plan))
        self.assertEqual(code, 1)
        self.assertIn("document docs/POSITIONING.md is missing", out)

    def test_done_optional_stage_needs_a_document(self):
        row = "| 8. Conversion |"
        line = next(line for line in self.fresh.splitlines() if line.startswith(row))
        extra = "| Optional: Form flow review | form review | done | | |"
        self.write(self.fresh.replace(line, line + "\n" + extra))
        code, out = run("check", str(self.plan))
        self.assertEqual(code, 1)
        self.assertIn("names no document", out)

    def test_design_system_cannot_be_skipped(self):
        self.set_status("6. Design system", "skipped: no time")
        self.write(self.fresh)
        code, out = run("check", str(self.plan))
        self.assertEqual(code, 1)
        self.assertIn("6. Design system: this stage cannot be skipped", out)

    def test_gate_cannot_be_skipped(self):
        self.set_status("10. Launch review", "skipped: launch tomorrow")
        self.write(self.fresh)
        code, out = run("check", str(self.plan))
        self.assertEqual(code, 1)
        self.assertIn("gate stage cannot be skipped", out)

    def test_gate_can_be_deferred(self):
        self.set_status("10. Launch review", "deferred: launch date moved")
        self.write(self.fresh)
        code, out = run("check", str(self.plan))
        self.assertEqual(code, 0)
        self.assertIn("deferred 1", out)

    def test_reason_required(self):
        self.set_status("9. Lead quiz", "skipped:")
        self.write(self.fresh)
        code, out = run("check", str(self.plan))
        self.assertEqual(code, 1)
        self.assertIn("needs a reason", out)

    def test_unknown_status(self):
        self.set_status("5. Typography", "finished")
        self.write(self.fresh)
        code, out = run("check", str(self.plan))
        self.assertEqual(code, 1)
        self.assertIn("unknown status 'finished'", out)

    def test_order_and_missing_stage(self):
        lines = [line for line in self.fresh.splitlines() if not line.startswith("| 6. Design system |")]
        self.write("\n".join(lines))
        code, out = run("check", str(self.plan))
        self.assertEqual(code, 1)
        self.assertIn("missing stage: 6. Design system", out)

    def test_optional_rows_allowed(self):
        row = "| 8. Conversion |"
        line = next(line for line in self.fresh.splitlines() if line.startswith(row))
        extra = "| Optional: Persuasion audit | pricing page review | pending | docs/WEBSITE.md | |"
        self.write(self.fresh.replace(line, line + "\n" + extra))
        code, out = run("check", str(self.plan))
        self.assertEqual(code, 0)
        self.assertIn("pending 11", out)

    def test_usage_and_unreadable(self):
        self.assertEqual(run()[0], 2)
        self.assertEqual(run("check", str(self.root / "nope.md"))[0], 2)


def run(*args):
    result = subprocess.run(
        [sys.executable, "-I", str(SCRIPT), *args],
        capture_output=True,
        text=True,
    )
    return result.returncode, result.stdout


if __name__ == "__main__":
    unittest.main()
```
