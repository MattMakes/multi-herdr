from __future__ import annotations

import hashlib
import json
import os
import shlex
import unittest
from pathlib import Path

from base import FLEET_ENV, REPO, RecreateTestCase, git, git_repo, write_files

from intakelib.recreate import authority, state

LOGO = b"\x89PNG\r\n\x1a\nthe outside logo bytes 7f3a"
MIT = "MIT License\n\nPermission is hereby granted, free of charge, to any person.\n"
OUTSIDE = {
    "app/cart/totals.py": "def sum_basket_lines(rows):\n    return sum(price * qty for price, qty in rows)\n",
    "app/receipts/printer.py": ("from app.cart.totals import sum_basket_lines\n\n\n"
                                "def render_receipt_block(rows):\n"
                                "    return 'TOTAL %d' % sum_basket_lines(rows)\n"),
    "app/admin/panel.py": "def ban_account_now(user):\n    return {'banned': user}\n",
    "app/reports/weekly.py": "def weekly_revenue_rollup(days):\n    return sum(days)\n",
    "tests/test_cart.py": ("from app.cart.totals import sum_basket_lines\n\n\n"
                           "def test_total():\n    assert sum_basket_lines([(2, 3)]) == 6\n"),
    "assets/logo.png": LOGO,
    "LICENSE": MIT,
}
SOURCE_MARKERS = ("sum_basket_lines", "render_receipt_block", "ban_account_now", "weekly_revenue_rollup",
                  "app/cart/totals.py", "assets/logo.png")
DISPOSITIONS = {"cart": "build", "receipts": "build", "reports": "later", "admin": "never"}
BUILD = ("cart", "receipts")
CLEAN_CODE = {
    "cart": {"src/basket/money.py": "def order_total(lines):\n    acc = 0\n    for line in lines:\n"
                                    "        acc += line['price_cents'] * line['qty']\n    return acc\n",
             "tests/test_money.py": "from basket.money import order_total\n\n\n"
                                    "def test_empty():\n    assert order_total([]) == 0\n"},
    "receipts": {"src/slips/layout.py": "from basket.money import order_total\n\n\n"
                                        "def slip(lines):\n    return {'sum': order_total(lines)}\n"},
}
SCAFFOLD = {"README.md": "# Shop\n\nAn internal shop app.\n", "pyproject.toml": "[project]\nname = \"shop\"\n"}
LICENCE_NAMES = ("LICENSE", "LICENCE", "COPYING", "NOTICE")


def read(path: Path):
    return json.loads(path.read_text(encoding="utf-8"))


def write(path: Path, data) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, indent=2), encoding="utf-8")
    return path


def sha(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def spec(unit: str, depends_on: list[str], wave: int) -> dict:
    title = {"cart": "Order totals", "receipts": "Receipt slips"}[unit]
    return {
        "spec_id": f"spec-{unit}",
        "unit": {"unit_id": unit, "capability_id": unit, "depends_on": depends_on, "wave": wave},
        "title": title,
        "summary": f"The unit gives {title.lower()} for the operator.",
        "behaviors": [{"behavior_id": "b1", "given": "an order with 2 lines", "when": "the operator asks",
                       "then": "the tool shows the sum of each price times its count"}],
        "state_model": {"entities": [], "transitions": [], "invariants": ["The total is never below zero."]},
        "ui_surface": {"screens": []},
        "test_seams": [{"seam_id": "cli", "kind": "cli", "description": "A command prints JSON."}],
        "unknowns": [],
        "asset_refs": [],
        "public_contract": [],
        "example_payloads": [],
        "scenarios": [{"scenario_id": "two-lines", "title": "The total of 2 lines", "behavior_ids": ["b1"],
                       "steps": [{"action": "run", "target": "total", "input": {"lines": 2}}],
                       "expect": [{"subject": "status", "op": "equals", "value": 0}]}],
        "provenance": {"unit_id": unit, "notes": "observed in run r1"},
        "review": {"reviewer": "sanitizer", "status": "approved", "notes": "clean"},
    }


def contract() -> dict:
    return {
        "schema_version": 1, "language": "python",
        "modules": [{"module_id": "mod-basket", "path": "src/basket", "units": ["cart"],
                     "purpose": "Holds the order total code."},
                    {"module_id": "mod-slips", "path": "src/slips", "units": ["receipts"],
                     "purpose": "Holds the slip code."}],
        "shared_types": [], "interfaces": [],
        "test_seams": [{"seam_id": "cli-json", "kind": "cli", "units": list(BUILD),
                        "description": "Each unit has 1 command that prints JSON."}],
        "asset_wiring": [],
        "commands": {"build": [["python3", "-m", "compileall", "src"]],
                     "test": [["python3", "-m", "unittest", "discover", "-s", "tests"]]},
        "dependencies": [],
    }


class PipelineCase(RecreateTestCase):
    def setUp(self) -> None:
        super().setUp()
        self.dest = self.tmp / "internal-app"
        git_repo(self.tmp / "outside", OUTSIDE)
        self.c = Path(self.ok("acquire", str(self.tmp / "outside"))["task_dir"])
        base = self.c.parent.parent
        self.d = base / "drafts" / self.c.name
        self.k = base / "clean" / self.c.name

    def cli(self, command: str, *args: str):
        return self.run_recreate(command, "--task", str(self.c), *args)

    def must(self, command: str, *args: str) -> dict:
        r = self.cli(command, *args)
        self.assertEqual(r.returncode, 0, f"{command}: {r.stderr}{r.stdout}")
        return json.loads(r.stdout)

    def select(self) -> None:
        for stage in ("capabilities", "graph", "triage"):
            self.must(stage)
        ids = {c["capability_id"] for c in read(self.c / "capabilities.json")["capabilities"]}
        self.assertEqual(ids, set(DISPOSITIONS))
        decision = write(self.tmp / "decision.json", {
            "proceed": True, "target_language": "python", "destination_path": str(self.dest),
            "dependency_policy": "stdlib-only", "capabilities": DISPOSITIONS})
        fleet = {k: os.environ.pop(k) for k in FLEET_ENV if k in os.environ}
        try:
            self.must("gate1", "--decision", str(decision))
        finally:
            os.environ.update(fleet)

    def bind(self, path: Path, data) -> Path:
        authority.record(state.load(str(self.c)), path, data)
        return path

    def hand_off(self) -> None:
        drafts = [write(self.d / "drafts" / "cart" / "spec.json", spec("cart", [], 0)),
                  write(self.d / "drafts" / "receipts" / "spec.json", spec("receipts", ["cart"], 1))]
        self.must("scan", *map(str, drafts))
        self.must("handoff", *map(str, drafts))
        write(self.k / "contract.json", contract())
        self.must("contract")

    def build_units(self) -> None:
        for unit, files in CLEAN_CODE.items():
            write_files(self.k / "units" / unit / "out", files)
        write_files(self.k / "out", SCAFFOLD)

    def record_gate2(self, status: dict[str, str] | None = None) -> None:
        status = status or {}
        scaffold = [f"out/{rel}" for rel in SCAFFOLD]
        for unit, files in CLEAN_CODE.items():
            paths = [f"units/{unit}/out/{rel}" for rel in files] + scaffold
            self.bind(self.c / "units" / unit / "verify.json", {
                "unit_id": unit, "status": status.get(unit, "passed"),
                "files": [{"path": p, "sha256": sha(self.k / p)} for p in paths]})

    def ready(self, status: dict[str, str] | None = None) -> None:
        self.select()
        self.hand_off()
        self.build_units()
        self.record_gate2(status)

    def export(self, *args: str):
        return self.cli("export", *args)

    def tree(self, root: Path) -> dict[str, bytes]:
        return {p.relative_to(root).as_posix(): p.read_bytes() for p in sorted(root.rglob("*"))
                if p.is_file() and ".git" not in p.relative_to(root).parts}

    def assert_refused(self, r, code: int, words: str) -> None:
        self.assertEqual(r.returncode, code, r.stderr + r.stdout)
        self.assertIn(words, r.stderr)
        self.assertNotIn("Traceback", r.stderr)


class TestFullPipeline(PipelineCase):
    def test_build_units_export_to_a_standalone_repo_with_1_commit(self) -> None:
        self.ready()
        out = json.loads(self.export().stdout)
        self.assertEqual((out["status"], out["units"]), ("exported", ["cart", "receipts"]))
        self.assertEqual(git(self.dest, "rev-list", "--count", "HEAD"), "1")
        self.assertEqual(git(self.dest, "status", "--porcelain"), "")
        self.assertEqual(out["commit"], git(self.dest, "rev-parse", "HEAD"))
        expected = {**{rel: body.encode() for f in CLEAN_CODE.values() for rel, body in f.items()},
                    **{rel: body.encode() for rel, body in SCAFFOLD.items()}}
        got = self.tree(self.dest)
        self.assertEqual({k: v for k, v in got.items() if k in expected}, expected)
        self.assertEqual(set(got) - set(expected),
                         {"capabilities.json", "assets-needed.json", ".recreate/export-record.json"})

    def test_internal_capability_list_names_only_passed_build_capabilities(self) -> None:
        self.ready()
        self.export()
        caps = read(self.dest / "capabilities.json")
        self.assertEqual(self.schema_errors(caps, "capability-list"), [])
        self.assertEqual(caps["target"]["kind"], "internal")
        self.assertEqual([c["capability_id"] for c in caps["capabilities"]], ["cart", "receipts"])
        self.assertEqual({c["decision"] for c in caps["capabilities"]}, {"build"})
        receipts = caps["capabilities"][1]
        self.assertEqual(receipts["depends_on"], ["cart"])
        self.assertEqual(receipts["evidence_files"], ["src/slips/layout.py"])

    def test_asset_checklist_names_each_slot_and_holds_no_asset_bytes(self) -> None:
        self.ready()
        self.export()
        needed = read(self.dest / "assets-needed.json")
        slot = "image-" + hashlib.sha256(b"image/assets/logo.png").hexdigest()[:10]
        self.assertEqual([(a["slot_id"], a["kind"], a["status"]) for a in needed["assets"]],
                         [(slot, "image", "needed")])
        self.assertNotIn(LOGO, b"".join(self.tree(self.dest).values()))

    def test_exported_tree_holds_no_source_text_licence_or_task_path(self) -> None:
        self.ready()
        self.export()
        blob = b"\n".join(self.tree(self.dest).values()).decode("utf-8")
        leaks = [m for m in (*SOURCE_MARKERS, str(self.c), str(self.d), str(self.k), "Permission is hereby")
                 if m in blob]
        self.assertEqual(leaks, [])
        names = [Path(p).name.upper() for p in self.tree(self.dest)]
        self.assertEqual([n for n in names if n.startswith(LICENCE_NAMES)], [])

    def test_clean_side_worker_inputs_hold_no_source_text_or_c_d_path(self) -> None:
        self.ready()
        self.export()
        inputs = [self.k / "context.json", *self.k.glob("briefs/**/*"), *self.k.glob("handoff/**/*"),
                  *self.k.glob("units/*/fixes.json")]
        blob = "\n".join(p.read_text(encoding="utf-8") for p in inputs if p.is_file() and p.name != ".lock")
        self.assertTrue(blob)
        self.assertEqual([m for m in (*SOURCE_MARKERS, str(self.c), str(self.d)) if m in blob], [])

    def test_compare_reads_the_exported_list_against_the_outside_list(self) -> None:
        self.ready()
        self.export()
        r = self.run_recreate("compare", str(self.c / "capabilities.json"), str(self.dest / "capabilities.json"))
        self.assertEqual(r.returncode, 0, r.stderr)
        report = json.loads(r.stdout)
        self.assertEqual(sorted(c["capability_id"] for c in report["only_outside"]), ["admin", "reports"])
        self.assertEqual([(c["outside_id"], c["inside_id"]) for c in report["in_both"]],
                         [("cart", "cart"), ("receipts", "receipts")])
        self.assertEqual(report["only_inside"], [])

    def test_stage_in_k_holds_the_tree_and_a_valid_manifest(self) -> None:
        self.ready()
        self.export()
        stage = self.k / "export-stage"
        manifest = read(stage / "export-manifest.json")
        self.assertEqual(self.schema_errors(manifest, "export-manifest"), [])
        self.assertEqual(self.tree(stage / "tree"), self.tree(self.dest))
        rows = {f["path"]: f["sha256"] for f in manifest["files"]}
        self.assertEqual(rows, {p: hashlib.sha256(b).hexdigest() for p, b in self.tree(self.dest).items()})

    def test_export_again_with_the_same_tree_adds_no_commit(self) -> None:
        self.ready()
        first = json.loads(self.export().stdout)
        r = self.export()
        self.assertEqual(r.returncode, 0, r.stderr)
        again = json.loads(r.stdout)
        self.assertEqual((again["status"], again["commit"], again["unchanged"]), ("exported", first["commit"], True))
        self.assertEqual(git(self.dest, "rev-list", "--count", "--all"), "1")


class TestOnlyPassedUnits(PipelineCase):
    def test_failed_unit_and_later_never_capabilities_stay_out(self) -> None:
        self.ready({"receipts": "failed"})
        out = json.loads(self.export().stdout)
        self.assertEqual(out["units"], ["cart"])
        self.assertNotIn("src/slips/layout.py", self.tree(self.dest))
        ids = [c["capability_id"] for c in read(self.dest / "capabilities.json")["capabilities"]]
        self.assertEqual(ids, ["cart"])

    def test_zero_passed_units_refuses_and_writes_nothing(self) -> None:
        self.ready({"cart": "blocked", "receipts": "needs-fix"})
        self.assert_refused(self.export(), 2, "no unit passed GATE 2")
        self.assertFalse(self.dest.exists())

    def test_unit_without_a_gate2_record_stays_out(self) -> None:
        self.ready()
        (self.c / "units" / "receipts" / "verify.json").unlink()
        out = json.loads(self.export().stdout)
        self.assertEqual(out["units"], ["cart"])

    def test_export_needs_an_approved_gate1(self) -> None:
        r = self.export("--dest", str(self.dest))
        self.assert_refused(r, 2, "GATE 1")


class TestIntegrity(PipelineCase):
    def test_tampered_file_refuses_before_any_write(self) -> None:
        self.ready()
        (self.k / "units" / "cart" / "out" / "src" / "basket" / "money.py").write_text("x = 1\n")
        self.assert_refused(self.export(), 5, "units/cart/out/src/basket/money.py")
        self.assertFalse(self.dest.exists())

    def test_tampered_scaffold_refuses(self) -> None:
        self.ready()
        (self.k / "out" / "README.md").write_text("# changed\n")
        self.assert_refused(self.export(), 5, "out/README.md")

    def test_file_not_in_the_gate2_record_refuses(self) -> None:
        self.ready()
        write_files(self.k / "units" / "cart" / "out", {"src/basket/extra.py": "y = 2\n"})
        self.assert_refused(self.export(), 5, "units/cart/out/src/basket/extra.py")

    def test_record_path_outside_the_unit_refuses(self) -> None:
        self.ready()
        record = self.c / "units" / "cart" / "verify.json"
        data = read(record)
        data["files"].append({"path": "units/receipts/out/src/slips/layout.py", "sha256": "0" * 64})
        self.bind(record, data)
        self.assert_refused(self.export(), 5, "units/receipts/out/src/slips/layout.py")

    def test_symlink_in_a_unit_refuses(self) -> None:
        self.ready()
        os.symlink("/etc/hosts", self.k / "units" / "cart" / "out" / "hosts")
        self.assert_refused(self.export(), 5, "units/cart/out/hosts")

    def test_third_party_licence_file_refuses(self) -> None:
        self.select()
        self.hand_off()
        self.build_units()
        write_files(self.k / "units" / "cart" / "out", {"NOTICE.txt": "Copyright someone else\n"})
        self.record_gate2()
        self.assert_refused(self.export(), 5, "NOTICE.txt")
        self.assertFalse(self.dest.exists())

    def test_copied_outside_asset_refuses(self) -> None:
        self.select()
        self.hand_off()
        self.build_units()
        (self.k / "out" / "static").mkdir()
        (self.k / "out" / "static" / "brand.png").write_bytes(LOGO)
        scaffold = [*SCAFFOLD, "static/brand.png"]
        for unit, files in CLEAN_CODE.items():
            paths = [f"units/{unit}/out/{rel}" for rel in files] + [f"out/{r}" for r in scaffold]
            self.bind(self.c / "units" / unit / "verify.json", {
                "unit_id": unit, "status": "passed",
                "files": [{"path": p, "sha256": sha(self.k / p)} for p in paths]})
        self.assert_refused(self.export(), 5, "static/brand.png")


class TestDestination(PipelineCase):
    def test_destination_inside_the_checkout_refuses(self) -> None:
        self.ready()
        self.assert_refused(self.export("--dest", str(REPO / "internal-app")), 2, "multi-herdr")

    def test_destination_inside_the_state_base_refuses(self) -> None:
        self.ready()
        self.assert_refused(self.export("--dest", str(self.k / "app")), 2, "state base")

    def test_non_empty_folder_that_is_not_a_repo_refuses(self) -> None:
        self.ready()
        write_files(self.dest, {"keep.txt": "mine\n"})
        self.assert_refused(self.export(), 2, "not empty")
        self.assertEqual(self.tree(self.dest), {"keep.txt": b"mine\n"})

    def test_existing_internal_repo_gets_a_clean_branch_and_keeps_main(self) -> None:
        self.ready()
        old = git_repo(self.dest, {"old.py": "old = 1\n"})
        out = json.loads(self.export().stdout)
        self.assertEqual(out["status"], "exported")
        self.assertEqual(out["branch"], f"recreate/{self.c.name}")
        self.assertEqual(git(self.dest, "rev-parse", "main"), old)
        self.assertEqual(git(self.dest, "rev-parse", "HEAD~1"), old)
        self.assertEqual(git(self.dest, "rev-parse", "--abbrev-ref", "HEAD"), out["branch"])
        self.assertEqual(self.tree(self.dest)["old.py"], b"old = 1\n")
        self.assertEqual(git(self.dest, "status", "--porcelain"), "")

    def test_dirty_internal_repo_refuses(self) -> None:
        self.ready()
        git_repo(self.dest, {"old.py": "old = 1\n"})
        (self.dest / "old.py").write_text("old = 2\n")
        self.assert_refused(self.export(), 2, "uncommitted")

    def test_non_writable_destination_stages_in_k_and_prints_the_command(self) -> None:
        self.ready()
        locked = self.tmp / "locked"
        locked.mkdir()
        locked.chmod(0o500)
        self.addCleanup(locked.chmod, 0o700)
        dest = locked / "app"
        r = self.export("--dest", str(dest))
        self.assertEqual(r.returncode, 3, r.stderr + r.stdout)
        out = json.loads(r.stdout)
        command = f"recreate export --task {shlex.quote(str(self.c))} --dest {shlex.quote(str(dest))}"
        self.assertEqual((out["status"], out["command"]), ("staged-for-operator", command))
        self.assertIn(command, r.stderr.splitlines())
        self.assertFalse(dest.exists())
        stage = self.k / "export-stage"
        self.assertEqual(read(stage / "export-manifest.json")["status"], "staged-for-operator")
        self.assertIn("src/basket/money.py", self.tree(stage / "tree"))


FAKE_HORCH = """#!/bin/sh
echo "$*" >> "$FAKE_HORCH_LOG"
n=$(wc -l < "$FAKE_HORCH_LOG" | tr -d ' ')
echo "spawned worker-$n (pane p$n)" >&2
"""
UNIT_TESTS = ["python3", "-m", "unittest", "discover", "-s", "tests", "-t", "."]
SCAFFOLD_UNIT = "scaffold"
SCAFFOLD_CHECK = ["python3", "-m", "compileall", "-q", "."]
ROLE_CODE = {
    "cart": {"basket/__init__.py": "", "tests/__init__.py": "",
             "basket/money.py": CLEAN_CODE["cart"]["src/basket/money.py"],
             "tests/test_money.py": ("import unittest\n\nfrom basket.money import order_total\n\n\n"
                                     "class MoneyTest(unittest.TestCase):\n    def test_two_lines(self):\n"
                                     "        lines = [{'price_cents': 250, 'qty': 2}, {'price_cents': 5, 'qty': 1}]\n"
                                     "        self.assertEqual(order_total(lines), 505)\n")},
    "receipts": {"slips/__init__.py": "", "tests/__init__.py": "",
                 "slips/layout.py": ("def slip(lines):\n    acc = 0\n    for line in lines:\n"
                                     "        acc += line['price_cents'] * line['qty']\n    return {'sum': acc}\n"),
                 "tests/test_layout.py": ("import unittest\n\nfrom slips.layout import slip\n\n\n"
                                          "class SlipTest(unittest.TestCase):\n    def test_sum(self):\n"
                                          "        self.assertEqual(slip([{'price_cents': 3, 'qty': 4}]), {'sum': 12})\n")},
}


class TestRolePipeline(PipelineCase):
    def setUp(self) -> None:
        super().setUp()
        horch = write_files(self.tmp / "bin", {"horch": FAKE_HORCH}) / "horch"
        horch.chmod(0o755)
        os.environ.update({"SKILL_INTAKE_MODE": "fleet", "HORCH_ROLE": "app-recreator",
                           "APP_RECREATE_HORCH": str(horch), "FAKE_HORCH_LOG": str(self.tmp / "horch.log")})

    def role(self, role: str, outputs, *flags: str) -> None:
        start = self._spawn(role, *flags)
        paths = outputs() if callable(outputs) else outputs
        write(Path(start["status_file"]), {"role": role, "status": "ok", "outputs": [str(p) for p in paths],
                                           "error": None})
        r = self.run_recreate("role-result", start["status_file"])
        self.assertEqual(r.returncode, 0, r.stderr + r.stdout)

    def _spawn(self, role: str, *flags: str) -> dict:
        r = self.run_recreate("spawn", role, "--task", str(self.c), *flags)
        self.assertEqual(r.returncode, 0, r.stderr + r.stdout)
        return json.loads(r.stdout)

    def draft(self, unit: str, review: str) -> Path:
        doc = spec(unit, ["cart"] if unit == "receipts" else [], 1 if unit == "receipts" else 0)
        doc["review"]["status"] = review
        return write(self.d / "drafts" / unit / "spec.json", doc)

    def unit_files(self, unit: str) -> list[Path]:
        root = write_files(self.k / "units" / unit / "out", ROLE_CODE[unit])
        report = write(self.k / "units" / unit / "report.json", self.unit_report(unit, "writer"))
        return [*(root / rel for rel in ROLE_CODE[unit]), report]

    def unit_report(self, unit: str, role: str) -> dict:
        return {"role": role, "unit": unit, "spec_id": f"spec-{unit}", "status": "complete",
                "changed_files": [f"units/{unit}/out/{rel}" for rel in sorted(ROLE_CODE[unit])],
                "verification": [{"argv": UNIT_TESTS, "exit_code": 0}]}

    def review(self, unit: str) -> list[Path]:
        doc = {**self.unit_report(unit, "reviewer"), "scenarios": [{"id": "two-lines", "result": "pass"}],
               "verdict": "pass", "verdicts": [{"item": i, "result": "pass"} for i in ("b1", "two-lines")]}
        return [write(self.k / "units" / unit / "review.json", doc)]

    def contract_files(self) -> list[Path]:
        doc = contract()
        doc["modules"] = [{"module_id": "mod-basket", "path": "basket", "units": ["cart"],
                           "purpose": "Holds the order total code."},
                          {"module_id": "mod-slips", "path": "slips", "units": ["receipts"],
                           "purpose": "Holds the slip code."}]
        doc["commands"]["test"] = [UNIT_TESTS]
        return [write(self.k / "contract.json", doc)]

    def status(self) -> dict:
        return self.must("status")

    def draft_units(self) -> None:
        for unit in BUILD:
            brief = self.must("brief", "analyst", "--unit", unit)
            self.assertTrue(Path(brief["brief"]).is_file())
            self.role("analyst", [self.draft(unit, "pending")], "--unit", unit)
            self.role("sanitizer", [self.draft(unit, "approved")], "--unit", unit)
        drafts = [str(self.d / "drafts" / u / "spec.json") for u in BUILD]
        self.must("scan", *drafts)
        self.must("handoff", *drafts)
        self.role("writer", self.contract_files)
        self.must("contract")

    def scaffold_report(self, role: str) -> dict:
        doc = {"role": role, "unit": SCAFFOLD_UNIT, "spec_id": f"spec-{SCAFFOLD_UNIT}", "status": "complete",
               "changed_files": [f"out/{rel}" for rel in sorted(SCAFFOLD)] if role == "writer" else [],
               "verification": [{"argv": SCAFFOLD_CHECK, "exit_code": 0}]}
        if role == "reviewer":
            doc.update(verdict="pass", verdicts=[{"item": SCAFFOLD_UNIT, "result": "pass"}])
        return doc

    def scaffold_files(self) -> list[Path]:
        root = write_files(self.k / "out", SCAFFOLD)
        report = write(self.k / "units" / SCAFFOLD_UNIT / "report.json", self.scaffold_report("writer"))
        return [*(root / rel for rel in SCAFFOLD), report]

    def write_scaffold(self) -> None:
        steps = [(a["step"], a["unit"]) for a in self.status()["next"]]
        self.assertEqual(steps, [("spawn-writer", SCAFFOLD_UNIT)])
        self.role("writer", self.scaffold_files, "--unit", SCAFFOLD_UNIT)
        self.role("reviewer", self.scaffold_review, "--unit", SCAFFOLD_UNIT)
        self.verify_next(SCAFFOLD_UNIT)

    def scaffold_review(self) -> list[Path]:
        return [write(self.k / "units" / SCAFFOLD_UNIT / "review.json", self.scaffold_report("reviewer"))]

    def verify_next(self, unit: str) -> None:
        board = self.status()
        self.assertEqual((board["active"], [(a["actor"], a["step"], a["unit"]) for a in board["next"]]),
                         ([], [("operator", "verify", unit)]))
        verified = self.must("verify", "--unit", unit)
        self.assertEqual({u["unit_id"]: u["status"] for u in verified["units"]}, {unit: "passed"})

    def write_units(self) -> None:
        for unit in BUILD:
            steps = [(a["step"], a["unit"]) for a in self.status()["next"]]
            self.assertEqual(steps, [("spawn-writer", unit)])
            self.role("writer", lambda u=unit: self.unit_files(u), "--unit", unit)
            self.role("reviewer", lambda u=unit: self.review(u), "--unit", unit)
            self.verify_next(unit)

    def clean_inputs(self) -> str:
        paths = [self.k / "context.json", *self.k.glob("briefs/**/*"), *self.k.glob("units/*/briefs/*"),
                 *self.k.glob("handoff/**/*"), *self.k.glob("units/*/fixes.json")]
        return "\n".join(p.read_text(encoding="utf-8") for p in paths if p.is_file() and p.name != ".lock")

    def test_acquire_to_compare_through_every_stage(self) -> None:
        self.select()
        self.draft_units()
        self.assertEqual([u["unit"] for u in self.status()["units"]], [SCAFFOLD_UNIT, *BUILD])
        self.assertEqual({u["state"] for u in self.status()["units"]}, {"handed-off"})
        self.write_scaffold()
        self.write_units()
        board = self.status()
        every = (SCAFFOLD_UNIT, *BUILD)
        self.assertEqual({u["unit"]: u["state"] for u in board["units"]}, {u: "passed" for u in every})
        self.assertEqual((board["active"], [(a["actor"], a["step"], a["unit"]) for a in board["next"]]),
                         ([], [("controller", "report", None)]))
        report = self.must("report")
        outcomes = {row["capability_id"]: row["outcome"] for row in read(Path(report["report"]))["capabilities"]}
        self.assertEqual(outcomes, {"cart": "passed", "receipts": "passed", "reports": "later", "admin": "never"})
        out = self.must("export")
        self.assertEqual((out["status"], out["units"]), ("exported", list(BUILD)))
        self.assertEqual(git(self.dest, "rev-list", "--count", "HEAD"), "1")
        expected = {rel for files in ROLE_CODE.values() for rel in files} | set(SCAFFOLD)
        self.assertEqual(set(self.tree(self.dest)),
                         expected | {"capabilities.json", "assets-needed.json", ".recreate/export-record.json"})
        blob = b"\n".join(self.tree(self.dest).values()).decode("utf-8")
        self.assertEqual([m for m in (*SOURCE_MARKERS, str(self.c), str(self.d), "Permission is hereby")
                          if m in blob], [])
        compared = self.run_recreate("compare", str(self.c / "capabilities.json"), str(self.dest / "capabilities.json"))
        self.assertEqual(compared.returncode, 0, compared.stderr)
        self.assertEqual(sorted(c["capability_id"] for c in json.loads(compared.stdout)["only_outside"]),
                         ["admin", "reports"])
        inputs = self.clean_inputs()
        self.assertIn("units/cart/out", inputs)
        self.assertEqual([m for m in (*SOURCE_MARKERS, str(self.c), str(self.d)) if m in inputs], [])


if __name__ == "__main__":
    unittest.main()
