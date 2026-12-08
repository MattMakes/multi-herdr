from __future__ import annotations

import hashlib
import json
import unittest
from pathlib import Path

from base import RecreateTestCase, bind, git, git_repo, write_files

OUTSIDE = {
    "app/cart/totals.py": "def sum_basket_lines(rows):\n    return sum(price * qty for price, qty in rows)\n",
    "app/receipts/printer.py": ("from app.cart.totals import sum_basket_lines\n\n\n"
                                "def render_receipt_block(rows):\n"
                                "    return 'TOTAL %d' % sum_basket_lines(rows)\n"),
    "app/admin/panel.py": "def ban_account_now(user):\n    return {'banned': user}\n",
    "app/reports/weekly.py": "def weekly_revenue_rollup(days):\n    return sum(days)\n",
}
TITLES = {"cart": "Order totals", "receipts": "Receipt slips", "reports": "Weekly rollup"}
DEPENDS = {"cart": [], "receipts": ["cart"], "reports": []}
MODULES = {"cart": "src/basket", "receipts": "src/slips", "reports": "src/rollup"}
MONEY = "src/basket/money.py"
MONEY_TEST = "tests/test_money.py"
CODE = {
    "cart": {MONEY: "def order_total(lines):\n    acc = 0\n    for line in lines:\n"
                    "        acc += line['price_cents'] * line['qty']\n    return acc\n",
             MONEY_TEST: "from basket.money import order_total\n\n\n"
                         "def test_empty():\n    assert order_total([]) == 0\n"},
    "receipts": {"src/slips/layout.py": "from basket.money import order_total\n\n\n"
                                        "def slip(lines):\n    return {'sum': order_total(lines)}\n"},
    "reports": {"src/rollup/week.py": "def week_sum(values):\n    total = 0\n    for v in values:\n"
                                      "        total += v\n    return total\n"},
}
NEW_MONEY = "def order_total(lines):\n    return sum(l['price_cents'] * l['qty'] for l in lines)\n"
SCAFFOLD = {"README.md": "# Shop\n\nAn internal shop app.\n", "pyproject.toml": "[project]\nname = \"shop\"\n"}
RECORD = ".recreate/export-record.json"
FIRST = {"cart": "build", "receipts": "build", "reports": "later", "admin": "never"}
SECOND = {"cart": "later", "receipts": "later", "reports": "build", "admin": "never"}
AGAIN = {"cart": "build", "receipts": "later", "reports": "build", "admin": "never"}


def read(path: Path):
    return json.loads(path.read_text(encoding="utf-8"))


def write(path: Path, data) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, indent=2), encoding="utf-8")
    return path


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def spec(unit: str) -> dict:
    title = TITLES[unit]
    return {
        "spec_id": f"spec-{unit}",
        "unit": {"unit_id": unit, "capability_id": unit, "depends_on": DEPENDS[unit],
                 "wave": 1 if DEPENDS[unit] else 0},
        "title": title,
        "summary": f"The unit gives {title.lower()} for the operator.",
        "behaviors": [{"behavior_id": "b1", "given": "a list of 2 numbers", "when": "the operator asks",
                       "then": "the tool shows the result"}],
        "state_model": {"entities": [], "transitions": [], "invariants": ["The result is never below zero."]},
        "ui_surface": {"screens": []},
        "test_seams": [{"seam_id": "cli", "kind": "cli", "description": "A command prints JSON."}],
        "unknowns": [],
        "asset_refs": [],
        "public_contract": [],
        "example_payloads": [],
        "scenarios": [{"scenario_id": "two", "title": "The result of 2 numbers", "behavior_ids": ["b1"],
                       "steps": [{"action": "run", "target": "result", "input": {"count": 2}}],
                       "expect": [{"subject": "status", "op": "equals", "value": 0}]}],
        "provenance": {"unit_id": unit, "notes": "observed in run r1"},
        "review": {"reviewer": "sanitizer", "status": "approved", "notes": "clean"},
    }


def contract(units: list[str]) -> dict:
    return {
        "schema_version": 1, "language": "python",
        "modules": [{"module_id": f"mod-{u}", "path": MODULES[u], "units": [u], "purpose": f"Holds the {u} code."}
                    for u in units],
        "shared_types": [], "interfaces": [],
        "test_seams": [{"seam_id": "cli-json", "kind": "cli", "units": units,
                        "description": "Each unit has 1 command that prints JSON."}],
        "asset_wiring": [],
        "commands": {"build": [["python3", "-m", "compileall", "src"]],
                     "test": [["python3", "-m", "unittest", "discover", "-s", "tests"]]},
        "dependencies": [],
    }


class IncrementalCase(RecreateTestCase):
    def setUp(self) -> None:
        super().setUp()
        self.dest = self.tmp / "internal-app"
        self.outside = self.tmp / "outside"
        git_repo(self.outside, OUTSIDE)
        self.seq = 0

    def cli(self, c: Path, command: str, *args: str):
        return self.run_recreate(command, "--task", str(c), *args)

    def must(self, c: Path, command: str, *args: str) -> dict:
        r = self.cli(c, command, *args)
        self.assertEqual(r.returncode, 0, f"{command}: {r.stderr}{r.stdout}")
        return json.loads(r.stdout)

    def task(self, dispositions: dict[str, str]) -> Path:
        c = Path(self.ok("acquire", str(self.outside))["task_dir"])
        for stage in ("capabilities", "graph", "triage"):
            self.must(c, stage)
        self.seq += 1
        decision = write(self.tmp / f"decision-{self.seq}.json", {
            "proceed": True, "target_language": "python", "destination_path": str(self.dest),
            "dependency_policy": "stdlib-only", "capabilities": dispositions})
        self.must(c, "gate1", "--decision", str(decision))
        return c

    def build(self, dispositions: dict[str, str], code: dict[str, dict[str, str]] | None = None,
              status: dict[str, str] | None = None) -> Path:
        c = self.task(dispositions)
        units = sorted(u for u, d in dispositions.items() if d == "build")
        base = c.parent.parent
        drafts = [write(base / "drafts" / c.name / "drafts" / u / "spec.json", spec(u)) for u in units]
        self.must(c, "scan", *map(str, drafts))
        self.must(c, "handoff", *map(str, drafts))
        k = base / "clean" / c.name
        write(k / "contract.json", contract(units))
        self.must(c, "contract")
        files = {**CODE, **(code or {})}
        write_files(k / "out", SCAFFOLD)
        for unit in units:
            write_files(k / "units" / unit / "out", files[unit])
            paths = [f"units/{unit}/out/{rel}" for rel in files[unit]] + [f"out/{rel}" for rel in SCAFFOLD]
            bind(c, c / "units" / unit / "verify.json", {
                "unit_id": unit, "status": (status or {}).get(unit, "passed"),
                "files": [{"path": p, "sha256": sha((k / p).read_bytes())} for p in paths]})
        return c

    def export(self, c: Path) -> dict:
        return self.must(c, "export")

    def first(self) -> dict:
        return self.export(self.build(FIRST))

    def tree(self) -> dict[str, bytes]:
        return {p.relative_to(self.dest).as_posix(): p.read_bytes() for p in sorted(self.dest.rglob("*"))
                if p.is_file() and ".git" not in p.relative_to(self.dest).parts}

    def capability_ids(self) -> list[str]:
        return [c["capability_id"] for c in read(self.dest / "capabilities.json")["capabilities"]]

    def person_commits(self, rel: str, body: str) -> str:
        write_files(self.dest, {rel: body})
        git(self.dest, "add", "--all")
        git(self.dest, "commit", "--quiet", "--message", "a person edits the app")
        return git(self.dest, "rev-parse", "HEAD")

    def assert_refused(self, r, words: str) -> None:
        self.assertEqual(r.returncode, 2, r.stderr + r.stdout)
        self.assertIn(words, r.stderr)
        self.assertNotIn("Traceback", r.stderr)


class TestSecondExportAdds(IncrementalCase):
    def test_files_of_all_3_units_are_present_after_the_second_export(self) -> None:
        self.first()
        self.export(self.build(SECOND))
        tree = self.tree()
        expected = {rel: body.encode() for files in CODE.values() for rel, body in files.items()}
        self.assertEqual({k: v for k, v in tree.items() if k in expected}, expected)

    def test_internal_capability_list_holds_all_3_capabilities(self) -> None:
        self.first()
        self.export(self.build(SECOND))
        caps = read(self.dest / "capabilities.json")
        self.assertEqual(self.schema_errors(caps, "capability-list"), [])
        self.assertEqual(self.capability_ids(), ["cart", "receipts", "reports"])
        receipts = next(c for c in caps["capabilities"] if c["capability_id"] == "receipts")
        self.assertEqual(receipts["depends_on"], ["cart"])

    def test_second_export_is_1_commit_on_a_new_branch_over_the_first(self) -> None:
        a = self.first()
        c = self.build(SECOND)
        b = self.export(c)
        self.assertEqual(b["branch"], f"recreate/{c.name}")
        self.assertEqual(git(self.dest, "rev-parse", "--abbrev-ref", "HEAD"), b["branch"])
        self.assertEqual(git(self.dest, "rev-parse", "HEAD~1"), a["commit"])
        self.assertEqual(git(self.dest, "rev-parse", a["branch"]), a["commit"])
        self.assertEqual(git(self.dest, "rev-list", "--count", "HEAD"), "2")
        self.assertEqual(git(self.dest, "status", "--porcelain"), "")
        self.assertEqual(git(self.dest, "remote"), "")

    def test_record_names_each_exported_file_with_its_hash_and_unit(self) -> None:
        self.first()
        self.export(self.build(SECOND))
        files = read(self.dest / RECORD)["files"]
        tree = self.tree()
        self.assertEqual(set(files), set(tree) - {RECORD})
        self.assertEqual({p: row["sha256"] for p, row in files.items()}, {p: sha(tree[p]) for p in files})
        self.assertEqual(files[MONEY]["unit"], "cart")
        self.assertEqual(files["src/rollup/week.py"]["unit"], "reports")


class TestReexportedUnit(IncrementalCase):
    def test_verified_reexport_replaces_the_file(self) -> None:
        self.first()
        self.export(self.build(AGAIN, {"cart": {**CODE["cart"], MONEY: NEW_MONEY}}))
        self.assertEqual(self.tree()[MONEY], NEW_MONEY.encode())
        self.assertEqual(read(self.dest / RECORD)["files"][MONEY]["sha256"], sha(NEW_MONEY.encode()))

    def test_unverified_reexport_keeps_the_earlier_file_and_capability(self) -> None:
        self.first()
        out = self.export(self.build(AGAIN, {"cart": {**CODE["cart"], MONEY: NEW_MONEY}}, {"cart": "failed"}))
        self.assertEqual(out["units"], ["reports"])
        self.assertEqual(self.tree()[MONEY], CODE["cart"][MONEY].encode())
        self.assertEqual(self.capability_ids(), ["cart", "receipts", "reports"])

    def test_reexport_without_a_file_removes_only_that_file(self) -> None:
        self.first()
        self.export(self.build(AGAIN, {"cart": {MONEY: CODE["cart"][MONEY]}}))
        tree = self.tree()
        self.assertNotIn(MONEY_TEST, tree)
        self.assertNotIn(MONEY_TEST, read(self.dest / RECORD)["files"])
        self.assertIn(MONEY, tree)
        self.assertIn("src/slips/layout.py", tree)


class TestPersonChanges(IncrementalCase):
    def test_export_stops_and_names_a_file_a_person_changed(self) -> None:
        self.first()
        head = self.person_commits(MONEY, "def order_total(lines):\n    return 0\n")
        c = self.build(AGAIN, {"cart": {**CODE["cart"], MONEY: NEW_MONEY}})
        self.assert_refused(self.cli(c, "export"), MONEY)
        self.assertEqual(git(self.dest, "rev-parse", "HEAD"), head)
        self.assertEqual(self.tree()[MONEY], b"def order_total(lines):\n    return 0\n")
        self.assertEqual(git(self.dest, "status", "--porcelain"), "")

    def test_export_stops_when_it_would_remove_a_file_a_person_changed(self) -> None:
        self.first()
        self.person_commits(MONEY_TEST, "def test_changed():\n    assert True\n")
        c = self.build(AGAIN, {"cart": {MONEY: CODE["cart"][MONEY]}})
        self.assert_refused(self.cli(c, "export"), MONEY_TEST)
        self.assertIn(MONEY_TEST, self.tree())

    def test_export_stops_when_it_would_overwrite_a_file_a_person_added(self) -> None:
        self.first()
        self.person_commits("src/rollup/week.py", "def week_sum(values):\n    return 1\n")
        self.assert_refused(self.cli(self.build(SECOND), "export"), "src/rollup/week.py")

    def test_person_change_that_the_export_does_not_touch_stays(self) -> None:
        self.first()
        changed = "from basket.money import order_total\n\n\ndef slip(lines):\n    return {}\n"
        self.person_commits("src/slips/layout.py", changed)
        self.person_commits("notes.txt", "mine\n")
        self.export(self.build(SECOND))
        tree = self.tree()
        self.assertEqual(tree["src/slips/layout.py"], changed.encode())
        self.assertEqual(tree["notes.txt"], b"mine\n")
        self.assertIn("src/rollup/week.py", tree)


if __name__ == "__main__":
    unittest.main()
