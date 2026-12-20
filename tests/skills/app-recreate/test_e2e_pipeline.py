from __future__ import annotations

import hashlib
import json
import os
import shlex
import subprocess
import time
import unittest
from pathlib import Path
from unittest import mock

from base import (FLEET_ENV, REPO, RecreateTestCase, approve_drafts, git, git_repo, load_schema, shared_state,
                  write_files)

from intakelib.recreate import app_domain, app_roles, authority, export, gate2, runner, state

LOGO = b"\x89PNG\r\n\x1a\nthe outside logo bytes 7f3a"
LOGO_SLOT = "image-" + hashlib.sha256(b"image/assets/logo.png").hexdigest()[:10]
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
             "tests/test_money.py": ("import sys\nimport unittest\nfrom pathlib import Path\n\n"
                                     "sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'src'))\n\n"
                                     "from basket.money import order_total\n\n\n"
                                     "class MoneyTest(unittest.TestCase):\n    def test_empty(self):\n"
                                     "        self.assertEqual(order_total([]), 0)\n")},
    "receipts": {"src/slips/layout.py": "from basket.money import order_total\n\n\n"
                                        "def slip(lines):\n    return {'sum': order_total(lines)}\n"},
}
SCAFFOLD = {"README.md": "# Shop\n\nAn internal shop app.\n", "pyproject.toml": "[project]\nname = \"shop\"\n"}
LICENCE_NAMES = ("LICENSE", "LICENCE", "COPYING", "NOTICE")
GENERATED = {"capabilities.json", "assets-needed.json", ".recreate/export-record.json"}
FAILING_TEST = ("import unittest\n\n\nclass BrokenTest(unittest.TestCase):\n"
                "    def test_broken(self):\n        self.assertEqual(1, 2)\n")
ROW_FIELDS = load_schema("unit-verify")["properties"]["files"]["items"]["properties"]
SANDBOX = runner.sandbox_kind()
NEEDS_SANDBOX = "the integration check needs an OS sandbox on this host"


def read(path: Path):
    return json.loads(path.read_text(encoding="utf-8"))


def write(path: Path, data) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, indent=2), encoding="utf-8")
    return path


def sha(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def file_row(k: Path, rel: str) -> dict:
    row = {"path": rel, "sha256": sha(k / rel)}
    if "mode" in ROW_FIELDS:
        row["mode"] = gate2.git_mode((k / rel).stat().st_mode)
    return row


def verify_record(task_id: str, unit: str, status: str, rows: list[dict]) -> dict:
    return {"unit_id": unit, "status": status, "task_id": task_id, "verified": "2026-12-08T00:00:00+00:00",
            "files": rows, "fix_iterations": 0, "max_fix_iterations": 3, "blocked_by": [], "reasons": [],
            "checks": []}


def bound_review(c: Path, unit: str) -> None:
    t = state.load(str(c))
    review = t.k / "units" / unit / "review.json"
    review.parent.mkdir(parents=True, exist_ok=True)
    review.write_text(json.dumps({"role": "reviewer", "unit": unit, "verdict": "pass"}), encoding="utf-8")
    log = app_roles.log_path(t)
    state.private_root(log.parent)
    wid = f"reviewer-{time.time_ns()}@unit-{unit}"
    start = {"kind": "start", "id": wid, "role": "reviewer", "unit": unit,
             "status_file": str(t.k / "units" / unit / "status" / f"{wid}.json"),
             "inputs": app_roles.review_inputs(t, unit)}
    end = {"kind": "end", "id": wid, "state": "done", "report_sha256": sha(review),
           "tree_sha256": app_roles.clean_tree(t, unit)}
    with log.open("a", encoding="utf-8") as f:
        f.write(json.dumps(start) + "\n" + json.dumps(end) + "\n")


def committed(root: Path) -> dict[str, tuple[str, bytes]]:
    found = {}
    for entry in filter(None, git(root, "ls-tree", "-r", "-z", "--full-tree", "HEAD").split("\0")):
        meta, path = entry.split("\t", 1)
        mode, _, oid = meta.split()
        blob = subprocess.run(["git", "cat-file", "blob", oid], cwd=root, capture_output=True, check=True)
        found[path] = (mode, blob.stdout)
    return found


def spec(cap: str, unit: str, depends_on: list[str], wave: int) -> dict:
    title = {"cart": "Order totals", "receipts": "Receipt slips"}[cap]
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
        "asset_refs": [{"slot_id": LOGO_SLOT, "use": "The shop logo on each slip."}] if cap == "cart" else [],
        "public_contract": [],
        "example_payloads": [],
        "scenarios": [{"scenario_id": "two-lines", "title": "The total of 2 lines", "behavior_ids": ["b1"],
                       "steps": [{"action": "run", "target": "total", "input": {"lines": 2}}],
                       "expect": [{"subject": "status", "op": "equals", "value": 0}]}],
        "provenance": {"unit_id": unit},
        "review": {"reviewer": "sanitizer", "status": "approved", "notes": "clean"},
    }


def contract(units: dict[str, str], test: list[list[str]] | None = None) -> dict:
    tests = [["python3", "-m", "unittest", "discover", "-s", "tests"]] if test is None else test
    return {
        "schema_version": 1, "language": "python",
        "modules": [{"module_id": "mod-basket", "path": "src/basket", "units": [units["cart"]],
                     "purpose": "Holds the order total code."},
                    {"module_id": "mod-slips", "path": "src/slips", "units": [units["receipts"]],
                     "purpose": "Holds the slip code."}],
        "shared_types": [], "interfaces": [],
        "test_seams": [{"seam_id": "cli-json", "kind": "cli", "units": sorted(units[c] for c in BUILD),
                        "description": "Each unit has 1 command that prints JSON."}],
        "asset_wiring": [],
        "commands": {"build": [["python3", "-m", "compileall", "-q", "src"]], "test": tests},
        "dependencies": [],
    }


class PipelineCase(RecreateTestCase):
    def setUp(self) -> None:
        super().setUp()
        self.dest = self.tmp / "internal-app"
        self.acquire_outside()

    @shared_state
    def acquire_outside(self) -> None:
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

    @shared_state
    def select(self, graph_change=None) -> None:
        for stage in ("capabilities", "graph"):
            self.must(stage)
        if graph_change:
            self.change_graph(graph_change)
        self.must("triage")
        caps = read(self.c / "capabilities.json")["capabilities"]
        self.assertEqual({c["capability_id"] for c in caps}, set(DISPOSITIONS))
        self.units = {c["capability_id"]: c["clean_id"] for c in caps}
        decision = write(self.tmp / "decision.json", {
            "proceed": True, "target_language": "python", "destination_path": str(self.dest),
            "dependency_policy": "stdlib-only", "capabilities": DISPOSITIONS,
            "packet_sha256": sha(self.c / "gate1-packet.json")})
        fleet = {k: os.environ.pop(k) for k in FLEET_ENV if k in os.environ}
        try:
            self.must("gate1", "--decision", str(decision))
        finally:
            os.environ.update(fleet)

    def bind(self, path: Path, data) -> Path:
        authority.record(state.load(str(self.c)), path, data)
        return path

    def unit(self, cap: str) -> str:
        return self.units[cap]

    def out(self, cap: str, rel: str = "") -> str:
        return f"units/{self.unit(cap)}/out/{rel}".rstrip("/")

    @shared_state
    def hand_off(self, test: list[list[str]] | None = None) -> None:
        cart, receipts = self.unit("cart"), self.unit("receipts")
        drafts = [write(self.d / "drafts" / cart / "spec.json", spec("cart", cart, [], 0)),
                  write(self.d / "drafts" / receipts / "spec.json", spec("receipts", receipts, [cart], 1))]
        self.must("scan", *map(str, drafts))
        approve_drafts(self.c, *drafts)
        self.must("handoff", *map(str, drafts))
        write(self.k / "contract.json", contract(self.units, test))
        self.must("contract")

    def build_units(self, extra: dict[str, dict[str, str | bytes]] | None = None) -> None:
        for cap, files in CLEAN_CODE.items():
            write_files(self.k / self.out(cap), {**files, **(extra or {}).get(cap, {})})
        write_files(self.k / "out", SCAFFOLD)

    def bind_record(self, cap: str, status: str, paths: list[str], task_id: str | None = None) -> Path:
        rows = [file_row(self.k, p) for p in sorted(paths)]
        bound_review(self.c, self.unit(cap))
        return self.bind(self.c / "units" / self.unit(cap) / "verify.json",
                         verify_record(task_id or self.c.name, self.unit(cap), status, rows))

    def unit_paths(self, cap: str) -> list[str]:
        root = self.k / self.out(cap)
        files = sorted(p.relative_to(self.k).as_posix() for p in root.rglob("*") if p.is_file())
        return files + [f"out/{rel}" for rel in SCAFFOLD]

    def bind_scaffold(self, *extra: str) -> None:
        rows = [file_row(self.k, f"out/{rel}") for rel in sorted((*SCAFFOLD, *extra))]
        bound_review(self.c, SCAFFOLD_UNIT)
        self.bind(self.c / "units" / SCAFFOLD_UNIT / "verify.json",
                  verify_record(self.c.name, SCAFFOLD_UNIT, "passed", rows))

    def record_gate2(self, status: dict[str, str] | None = None) -> None:
        self.bind_scaffold()
        for cap in CLEAN_CODE:
            self.bind_record(cap, (status or {}).get(cap, "passed"), self.unit_paths(cap))

    def built(self, *caps: str) -> list[str]:
        return sorted(self.unit(c) for c in caps)

    def id_map(self) -> Path:
        return write(self.tmp / "ids.json", {c: self.unit(c) for c in BUILD})

    @shared_state
    def ready_with(self, extra: dict[str, dict[str, str | bytes]], test: list[list[str]] | None = None) -> None:
        self.select()
        self.hand_off(test)
        self.build_units(extra)
        self.record_gate2()

    @shared_state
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
        self.assertEqual((out["status"], out["units"]), ("exported", self.built("cart", "receipts")))
        self.assertEqual(git(self.dest, "rev-list", "--count", "HEAD"), "1")
        self.assertEqual(git(self.dest, "status", "--porcelain"), "")
        self.assertEqual(out["commit"], git(self.dest, "rev-parse", "HEAD"))
        expected = {**{rel: body.encode() for f in CLEAN_CODE.values() for rel, body in f.items()},
                    **{rel: body.encode() for rel, body in SCAFFOLD.items()}}
        got = self.tree(self.dest)
        self.assertEqual({k: v for k, v in got.items() if k in expected}, expected)
        self.assertEqual(set(got) - set(expected), GENERATED)
        staged = self.tree(self.k / "export-stage" / "tree")
        self.assertEqual(committed(self.dest), {p: ("100644", data) for p, data in staged.items()})

    def test_internal_capability_list_names_only_passed_build_capabilities(self) -> None:
        self.ready()
        self.export()
        caps = read(self.dest / "capabilities.json")
        self.assertEqual(self.schema_errors(caps, "capability-list"), [])
        self.assertEqual(caps["target"]["kind"], "internal")
        self.assertEqual([c["capability_id"] for c in caps["capabilities"]], self.built("cart", "receipts"))
        self.assertEqual([c["clean_id"] for c in caps["capabilities"]], self.built("cart", "receipts"))
        self.assertEqual({c["decision"] for c in caps["capabilities"]}, {"build"})
        receipts = next(c for c in caps["capabilities"] if c["capability_id"] == self.unit("receipts"))
        self.assertEqual((receipts["title"], receipts["summary"]),
                         ("Receipt slips", "The unit gives receipt slips for the operator."))
        self.assertEqual(receipts["depends_on"], [self.unit("cart")])
        self.assertEqual(receipts["evidence_files"], ["src/slips/layout.py"])

    def test_asset_checklist_names_each_slot_and_holds_no_asset_bytes(self) -> None:
        self.ready()
        self.export()
        needed = read(self.dest / "assets-needed.json")
        self.assertEqual([(a["slot_id"], a["kind"], a["status"], a["used_by"]) for a in needed["assets"]],
                         [(LOGO_SLOT, "image", "needed", [self.unit("cart")])])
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
        r = self.run_recreate("compare", str(self.c / "capabilities.json"), str(self.dest / "capabilities.json"),
                              "--map", str(self.id_map()))
        self.assertEqual(r.returncode, 0, r.stderr)
        report = json.loads(r.stdout)
        self.assertEqual(sorted(c["capability_id"] for c in report["only_outside"]), ["admin", "reports"])
        self.assertEqual([(c["outside_id"], c["inside_id"]) for c in report["in_both"]],
                         [("cart", self.unit("cart")), ("receipts", self.unit("receipts"))])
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
        self.assertEqual(out["units"], [self.unit("cart")])
        self.assertNotIn("src/slips/layout.py", self.tree(self.dest))
        ids = [c["capability_id"] for c in read(self.dest / "capabilities.json")["capabilities"]]
        self.assertEqual(ids, [self.unit("cart")])

    def test_zero_passed_units_refuses_and_writes_nothing(self) -> None:
        self.ready({"cart": "blocked", "receipts": "needs-fix"})
        self.assert_refused(self.export(), 2, "no unit passed GATE 2")
        self.assertFalse(self.dest.exists())

    def test_unit_without_a_gate2_record_stays_out(self) -> None:
        self.ready()
        (self.c / "units" / self.unit("receipts") / "verify.json").unlink()
        out = json.loads(self.export().stdout)
        self.assertEqual(out["units"], [self.unit("cart")])

    def test_record_older_than_an_upstream_record_stays_out(self) -> None:
        self.ready()
        self.bind_record("cart", "passed", self.unit_paths("cart"))
        out = json.loads(self.export().stdout)
        self.assertEqual(out["units"], [self.unit("cart")])
        self.assertNotIn("src/slips/layout.py", self.tree(self.dest))

    def test_halted_task_refuses_and_writes_nothing(self) -> None:
        self.ready()
        folder = app_domain.incident_folders(state.load(str(self.c)), None)[0]
        write(folder / "inc-0badf00d.json", {"incident_id": "inc-0badf00d"})
        self.assert_refused(self.export(), 2, "unresolved task-level domain incident")
        self.assertFalse(self.dest.exists())

    def test_export_needs_an_approved_gate1(self) -> None:
        r = self.export("--dest", str(self.dest))
        self.assert_refused(r, 2, "GATE 1")


class TestIntegrity(PipelineCase):
    def test_tampered_file_refuses_before_any_write(self) -> None:
        self.ready()
        (self.k / self.out("cart", "src/basket/money.py")).write_text("x = 1\n")
        self.assert_refused(self.export(), 5, self.out("cart", "src/basket/money.py"))
        self.assertFalse(self.dest.exists())

    def test_tampered_scaffold_refuses(self) -> None:
        self.ready()
        (self.k / "out" / "README.md").write_text("# changed\n")
        self.assert_refused(self.export(), 5, "out/README.md")

    def test_unit_over_a_scaffold_that_did_not_pass_refuses_before_any_write(self) -> None:
        self.select()
        self.hand_off()
        self.build_units()
        rows = [file_row(self.k, f"out/{rel}") for rel in SCAFFOLD]
        self.bind(self.c / "units" / SCAFFOLD_UNIT / "verify.json",
                  verify_record(self.c.name, SCAFFOLD_UNIT, "failed", rows))
        for cap in CLEAN_CODE:
            self.bind_record(cap, "passed", self.unit_paths(cap))
        r = self.export()
        self.assert_refused(r, 5, self.unit("cart"))
        self.assertIn(self.unit("receipts"), r.stderr)
        self.assertFalse(self.dest.exists())

    def test_file_not_in_the_gate2_record_refuses(self) -> None:
        self.ready()
        write_files(self.k / self.out("cart"), {"src/basket/extra.py": "y = 2\n"})
        self.assert_refused(self.export(), 5, self.out("cart", "src/basket/extra.py"))

    def test_record_path_outside_the_unit_refuses(self) -> None:
        self.ready()
        record = self.c / "units" / self.unit("cart") / "verify.json"
        data = read(record)
        other = self.out("receipts", "src/slips/layout.py")
        data["files"].append(file_row(self.k, other))
        self.bind(record, data)
        self.assert_refused(self.export(), 5, other)

    def test_symlink_in_a_unit_refuses(self) -> None:
        self.ready()
        os.symlink("/etc/hosts", self.k / self.out("cart", "hosts"))
        self.assert_refused(self.export(), 5, self.out("cart", "hosts"))

    def test_third_party_licence_file_refuses(self) -> None:
        names = ("COPYING", "Licence-extra.md", "NOTICE VENDOR", "NOTICE.txt", "NOTICE_VENDOR")
        self.ready_with({"cart": {name: "Copyright someone else\n" for name in names}})
        r = self.export()
        self.assert_refused(r, 5, "licence or notice file")
        self.assertIn(", ".join(names), r.stderr)
        self.assertFalse(self.dest.exists())

    def test_record_of_another_task_refuses(self) -> None:
        self.ready()
        self.bind_record("cart", "passed", self.unit_paths("cart"), task_id="r-other-task")
        self.assert_refused(self.export(), 5, "r-other-task")
        self.assertFalse(self.dest.exists())

    def test_record_that_fails_its_schema_refuses(self) -> None:
        self.ready()
        record = self.c / "units" / self.unit("cart") / "verify.json"
        data = read(record)
        del data["checks"]
        self.bind(record, data)
        self.assert_refused(self.export(), 5, "unit-verify")

    def test_file_and_folder_on_1_path_refuse_before_any_write(self) -> None:
        self.ready_with({"cart": {"docs": "a file\n"}, "receipts": {"docs/index.txt": "a page\n"}})
        r = self.export()
        self.assert_refused(r, 5, self.out("cart", "docs"))
        self.assertIn(self.out("receipts", "docs/index.txt"), r.stderr)
        self.assertFalse(self.dest.exists())

    def test_names_that_differ_only_in_case_refuse(self) -> None:
        self.ready_with({"cart": {"docs/Guide.md": "one\n"}, "receipts": {"docs/guide.md": "two\n"}})
        r = self.export()
        self.assert_refused(r, 5, "differ only in case")
        self.assertFalse(self.dest.exists())

    def test_folders_that_differ_only_in_case_refuse_before_the_stage(self) -> None:
        self.ready_with({"cart": {"Docs/one.txt": "one\n"}, "receipts": {"docs/two.txt": "two\n"}})
        r = self.export()
        self.assert_refused(r, 5, "differ only in case")
        self.assertIn("Docs", r.stderr)
        self.assertFalse(self.dest.exists())
        self.assertFalse((self.k / "export-stage").exists())

    def test_oversized_file_refuses_without_a_full_read(self) -> None:
        self.ready()
        with open(self.k / self.out("cart", "src/basket/money.py"), "r+b") as f:
            f.truncate(gate2.FILE_LIMIT * 64)
        self.assert_refused(self.export(), 5, "larger than")

    def test_oversized_file_is_read_no_further_than_the_limit(self) -> None:
        big = self.tmp / "big.bin"
        with open(big, "wb") as f:
            f.truncate(gate2.FILE_LIMIT * 64)
        reads = []
        real = os.fdopen

        def counted(fd, *args, **kwargs):
            f = real(fd, *args, **kwargs)
            read = f.read
            f.read = lambda n=-1: reads.append(n) or read(n)
            return f

        with mock.patch.object(export.os, "fdopen", counted):
            with self.assertRaisesRegex(export.IntegrityFailure, "larger than"):
                export._bounded(os.open(big, os.O_RDONLY), gate2.FILE_LIMIT, "big.bin", export.IntegrityFailure)
        self.assertEqual(reads, [])

    def test_contract_record_of_another_handoff_generation_refuses(self) -> None:
        self.ready()
        record = read(self.k / "contract-record.json")
        record["generation"]["package_sha256"] = "0" * 64
        self.bind(self.k / "contract-record.json", record)
        self.record_gate2()
        self.assert_refused(self.export(), 5, "generation")
        self.assertFalse(self.dest.exists())

    def test_contract_record_of_other_units_refuses(self) -> None:
        self.ready()
        record = read(self.k / "contract-record.json")
        record["units"] = [self.unit("cart")]
        self.bind(self.k / "contract-record.json", record)
        self.record_gate2()
        self.assert_refused(self.export(), 5, "units")

    def test_unreadable_folder_in_a_unit_refuses(self) -> None:
        self.ready()
        hidden = write_files(self.k / self.out("cart", "secret"), {"extra.py": "z = 3\n"})
        hidden.chmod(0)
        self.addCleanup(hidden.chmod, 0o700)
        self.assert_refused(self.export(), 5, "secret")
        self.assertFalse(self.dest.exists())

    def test_git_metadata_path_refuses_before_any_write(self) -> None:
        self.ready_with({"cart": {".git/hooks/post-commit": "#!/bin/sh\nexit 0\n"}})
        self.assert_refused(self.export(), 5, ".git")
        self.assertFalse(self.dest.exists())

    def change_graph(self, change) -> None:
        graph = read(self.c / "graph.json")
        change(graph)
        self.bind(self.c / "graph.json", graph)

    def test_graph_of_another_capability_list_refuses(self) -> None:
        self.ready()
        self.change_graph(lambda g: g.update(capability_list_sha256="0" * 64))
        self.assert_refused(self.export(), 2, "C/graph.json changed after the GATE 1 decision")
        self.assertFalse(self.dest.exists())

    def test_graph_with_no_capability_list_digest_refuses(self) -> None:
        self.ready()
        self.change_graph(lambda g: g.pop("capability_list_sha256", None))
        self.assert_refused(self.export(), 2, "C/graph.json changed after the GATE 1 decision")
        self.assertFalse(self.dest.exists())

    def test_export_graph_check_refuses_a_graph_of_another_list(self) -> None:
        self.ready()
        self.change_graph(lambda g: g.update(capability_list_sha256="0" * 64))
        with self.assertRaisesRegex(export.IntegrityFailure, "capability_list_sha256"):
            export.graph_deps(state.load(str(self.c)))

    def test_dependencies_come_from_the_graph(self) -> None:
        self.select(lambda g: [n.update(depends_on=[]) for n in g["units"]["nodes"]])
        cart, receipts = self.unit("cart"), self.unit("receipts")
        drafts = [write(self.d / "drafts" / cart / "spec.json", spec("cart", cart, [], 0)),
                  write(self.d / "drafts" / receipts / "spec.json", spec("receipts", receipts, [], 1))]
        self.must("scan", *map(str, drafts))
        approve_drafts(self.c, *drafts)
        self.must("handoff", *map(str, drafts))
        write(self.k / "contract.json", contract(self.units, None))
        self.must("contract")
        self.build_units()
        self.record_gate2()
        self.assertEqual(self.export().returncode, 0)
        caps = read(self.dest / "capabilities.json")["capabilities"]
        self.assertEqual({c["capability_id"]: c["depends_on"] for c in caps},
                         {self.unit("cart"): [], self.unit("receipts"): []})

    def test_copied_outside_asset_refuses(self) -> None:
        self.select()
        self.hand_off()
        self.build_units()
        write_files(self.k / "out", {"static/brand.png": LOGO})
        self.bind_scaffold("static/brand.png")
        for unit in CLEAN_CODE:
            self.bind_record(unit, "passed", self.unit_paths(unit) + ["out/static/brand.png"])
        self.assert_refused(self.export(), 5, "static/brand.png")


class TestIntegration(PipelineCase):
    def stage_manifest(self) -> dict:
        return read(self.k / "export-stage" / "export-manifest.json")

    @unittest.skipUnless(SANDBOX, NEEDS_SANDBOX)
    def test_export_builds_and_tests_the_delivered_tree(self) -> None:
        self.ready()
        out = json.loads(self.export().stdout)
        self.assertEqual((out["status"], out["integration"]), ("exported", "passed"))
        argvs = [run["argv"] for run in self.stage_manifest()["integration"]["runs"]]
        self.assertEqual(argvs, [["python3", "-m", "compileall", "-q", "src"],
                                 ["python3", "-m", "unittest", "discover", "-s", "tests"]])

    @unittest.skipUnless(SANDBOX, NEEDS_SANDBOX)
    def test_failing_contract_test_stops_the_delivery(self) -> None:
        self.ready_with({"cart": {"tests/test_broken.py": FAILING_TEST}})
        r = self.export()
        self.assertEqual(r.returncode, 6, r.stderr + r.stdout)
        self.assertIn("integration failure: the command python3 -m unittest discover -s tests ends fail", r.stderr)
        self.assertIn("AssertionError: 1 != 2", r.stderr)
        self.assertEqual(self.tree(self.dest), {})
        self.assertEqual(git(self.dest, "for-each-ref"), "")
        self.assertEqual(git(self.dest, "ls-files"), "")
        self.assertEqual(self.stage_manifest()["integration"]["status"], "failed")
        self.assertNotIn("AssertionError", json.dumps(self.stage_manifest()))

    @unittest.skipUnless(SANDBOX, NEEDS_SANDBOX)
    def test_contract_without_a_test_command_reports_an_untested_tree(self) -> None:
        self.ready_with({}, test=[])
        r = self.export()
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(json.loads(r.stdout)["integration"], "not-tested")
        self.assertIn("the exported tree is not tested", r.stderr)

    def approve_toolchains(self, *roots: str) -> None:
        folder = state.operator_root(state.load(str(self.c)))
        state.private_root(folder)
        write(folder / "toolchains.json", {"read_roots": list(roots)})

    def toolchain_tool(self) -> Path:
        root = Path(os.path.realpath(self.tmp)) / "toolchain"
        tool = root / "bin" / "rtool-5c2e"
        tool.parent.mkdir(parents=True)
        tool.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
        tool.chmod(0o755)
        return tool

    def test_bad_toolchain_grant_refuses_before_any_write(self) -> None:
        self.ready()
        self.approve_toolchains("/")
        self.assert_refused(self.export(), 2, "O/toolchains.json")
        self.assertFalse(self.dest.exists())

    @unittest.skipUnless(SANDBOX, NEEDS_SANDBOX)
    def test_export_check_reads_only_the_toolchain_folder_that_the_operator_approves(self) -> None:
        tool = self.toolchain_tool()
        self.ready_with({}, test=[[str(tool)]])
        r = self.export()
        self.assertEqual(r.returncode, 6, r.stderr + r.stdout)
        self.assertEqual(self.stage_manifest()["integration"]["status"], "failed")
        self.approve_toolchains(str(tool.parent.parent))
        r = self.export()
        self.assertEqual(r.returncode, 0, r.stderr + r.stdout)
        self.assertEqual(json.loads(r.stdout)["integration"], "passed")

    def test_no_sandbox_reports_an_unverified_tree(self) -> None:
        self.ready()
        r = self.run_recreate("export", "--task", str(self.c), env={"APP_RECREATE_NO_SANDBOX": "1"})
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(json.loads(r.stdout)["integration"], "unverified")
        self.assertIn("the exported tree is not tested", r.stderr)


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

    def test_destination_other_than_the_gate1_destination_refuses(self) -> None:
        self.ready()
        other = self.tmp / "other-app"
        self.assert_refused(self.export("--dest", str(other)), 2, "destination_path")
        self.assertFalse(other.exists())
        self.assertFalse(self.dest.exists())

    def test_manifest_is_bound_in_the_authority_root(self) -> None:
        self.ready()
        self.export()
        t = state.load(str(self.c))
        got = authority.trusted(t, self.k / "export-stage" / "export-manifest.json")
        self.assertEqual(got.doc["status"], "exported")

    def test_non_writable_destination_stages_in_k_and_prints_the_command(self) -> None:
        locked = self.tmp / "locked"
        locked.mkdir()
        self.dest = dest = locked / "app"
        self.ready()
        locked.chmod(0o500)
        self.addCleanup(locked.chmod, 0o700)
        r = self.export("--dest", str(dest))
        self.assertEqual(r.returncode, 3, r.stderr + r.stdout)
        out = json.loads(r.stdout)
        command = f"recreate export --task {shlex.quote(str(self.c))} --dest {shlex.quote(str(dest))}"
        self.assertEqual((out["status"], out["command"]), ("staged-for-operator", command))
        self.assertIn(command, r.stderr.splitlines())
        self.assertFalse(dest.exists())
        stage = self.k / "export-stage"
        manifest = (stage / "export-manifest.json").read_text(encoding="utf-8")
        self.assertEqual(json.loads(manifest)["status"], "staged-for-operator")
        self.assertNotIn("command", json.loads(manifest))
        self.assertNotIn(str(self.c), manifest)
        self.assertIn("src/basket/money.py", self.tree(stage / "tree"))


FAKE_HORCH = """#!/bin/sh
echo "$*" >> "$FAKE_HORCH_LOG"
n=$(wc -l < "$FAKE_HORCH_LOG" | tr -d ' ')
echo "spawned worker-$n (pane p$n)" >&2
"""
UNIT_TESTS = ["python3", "-m", "unittest", "discover", "-s", "tests", "-t", "."]
SCAFFOLD_UNIT = "scaffold"
SCAFFOLD_CHECK = ["python3", "-m", "compileall", "-q", "."]
SCAFFOLD_RESULTS = ["python3", "report-results", SCAFFOLD_UNIT]
RESULTS_SCRIPT = ("import json\nimport os\nimport sys\n\npath = os.environ.get('RECREATE_RESULTS')\nif path:\n"
                  "    with open(path, 'a', encoding='utf-8') as f:\n        for item in sys.argv[1:]:\n"
                  "            f.write(json.dumps({'id': item, 'result': 'pass'}) + '\\n')\n")
TEST_HEAD = "import json\nimport os\nimport unittest\n\n"
REPORT_PASS = ("        path = os.environ.get('RECREATE_RESULTS')\n"
               "        if path:\n            with open(path, 'a', encoding='utf-8') as f:\n"
               "                for item in ('b1', 'two-lines'):\n"
               "                    f.write(json.dumps({'id': item, 'result': 'pass'}) + '\\n')\n")
ROLE_SCAFFOLD = {**SCAFFOLD, "report-results": RESULTS_SCRIPT}
ROLE_CODE = {
    "cart": {"basket/__init__.py": "", "tests/__init__.py": "",
             "basket/money.py": CLEAN_CODE["cart"]["src/basket/money.py"],
             "tests/test_money.py": (TEST_HEAD + "from basket.money import order_total\n\n\n"
                                     "class MoneyTest(unittest.TestCase):\n    def test_two_lines(self):\n"
                                     "        lines = [{'price_cents': 250, 'qty': 2}, {'price_cents': 5, 'qty': 1}]\n"
                                     "        self.assertEqual(order_total(lines), 505)\n" + REPORT_PASS)},
    "receipts": {"slips/__init__.py": "", "tests/__init__.py": "",
                 "slips/layout.py": ("def slip(lines):\n    acc = 0\n    for line in lines:\n"
                                     "        acc += line['price_cents'] * line['qty']\n    return {'sum': acc}\n"),
                 "tests/test_layout.py": (TEST_HEAD + "from slips.layout import slip\n\n\n"
                                          "class SlipTest(unittest.TestCase):\n    def test_sum(self):\n"
                                          "        self.assertEqual(slip([{'price_cents': 3, 'qty': 4}]), {'sum': 12})\n"
                                          + REPORT_PASS)},
}


class RolePipelineCase(PipelineCase):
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

    def draft(self, cap: str, review: str) -> Path:
        deps, wave = ([self.unit("cart")], 1) if cap == "receipts" else ([], 0)
        doc = spec(cap, self.unit(cap), deps, wave)
        doc["review"]["status"] = review
        return write(self.d / "drafts" / self.unit(cap) / "spec.json", doc)

    def unit_files(self, cap: str) -> list[Path]:
        unit = self.unit(cap)
        root = write_files(self.k / self.out(cap), ROLE_CODE[cap])
        report = write(self.k / "units" / unit / "report.json", self.unit_report(cap, "writer"))
        return [*(root / rel for rel in ROLE_CODE[cap]), report]

    def unit_report(self, cap: str, role: str) -> dict:
        unit = self.unit(cap)
        return {"role": role, "unit": unit, "spec_id": f"spec-{unit}", "status": "complete",
                "changed_files": [self.out(cap, rel) for rel in sorted(ROLE_CODE[cap])],
                "verification": [{"argv": UNIT_TESTS, "exit_code": 0}]}

    def review(self, cap: str) -> list[Path]:
        doc = {**self.unit_report(cap, "reviewer"), "scenarios": [{"id": "two-lines", "result": "pass"}],
               "verdict": "pass", "verdicts": [{"item": i, "result": "pass"} for i in ("b1", "two-lines")]}
        return [write(self.k / "units" / self.unit(cap) / "review.json", doc)]

    def contract_files(self) -> list[Path]:
        doc = contract(self.units)
        doc["modules"] = [{"module_id": "mod-basket", "path": "basket", "units": [self.unit("cart")],
                           "purpose": "Holds the order total code."},
                          {"module_id": "mod-slips", "path": "slips", "units": [self.unit("receipts")],
                           "purpose": "Holds the slip code."}]
        doc["commands"] = {"build": [SCAFFOLD_CHECK, SCAFFOLD_RESULTS], "test": [UNIT_TESTS]}
        return [write(self.k / "contract.json", doc)]

    def status(self) -> dict:
        return self.must("status")

    def draft_units(self) -> None:
        for cap in BUILD:
            unit = self.unit(cap)
            brief = self.must("brief", "analyst", "--unit", unit)
            self.assertTrue(Path(brief["brief"]).is_file())
            self.role("analyst", [self.draft(cap, "pending")], "--unit", unit)
            self.must("scan", str(self.d / "drafts" / unit / "spec.json"))
            self.role("sanitizer", lambda: [self.draft(cap, "approved")], "--unit", unit)
        drafts = [str(self.d / "drafts" / self.unit(c) / "spec.json") for c in BUILD]
        self.must("scan", *drafts)
        self.must("handoff", *drafts)
        self.role("writer", self.contract_files)
        self.must("contract")

    def scaffold_report(self, role: str) -> dict:
        doc = {"role": role, "unit": SCAFFOLD_UNIT, "spec_id": f"spec-{SCAFFOLD_UNIT}", "status": "complete",
               "changed_files": [f"out/{rel}" for rel in sorted(ROLE_SCAFFOLD)] if role == "writer" else [],
               "verification": [{"argv": argv, "exit_code": 0} for argv in (SCAFFOLD_CHECK, SCAFFOLD_RESULTS)]}
        if role == "reviewer":
            doc.update(verdict="pass", verdicts=[{"item": SCAFFOLD_UNIT, "result": "pass"}])
        return doc

    def scaffold_files(self) -> list[Path]:
        root = write_files(self.k / "out", ROLE_SCAFFOLD)
        report = write(self.k / "units" / SCAFFOLD_UNIT / "report.json", self.scaffold_report("writer"))
        return [*(root / rel for rel in ROLE_SCAFFOLD), report]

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
        for cap in BUILD:
            unit = self.unit(cap)
            steps = [(a["step"], a["unit"]) for a in self.status()["next"]]
            self.assertEqual(steps, [("spawn-writer", unit)])
            self.role("writer", lambda c=cap: self.unit_files(c), "--unit", unit)
            self.role("reviewer", lambda c=cap: self.review(c), "--unit", unit)
            self.verify_next(unit)

    def clean_inputs(self) -> str:
        paths = [self.k / "context.json", *self.k.glob("briefs/**/*"), *self.k.glob("units/*/briefs/*"),
                 *self.k.glob("handoff/**/*"), *self.k.glob("units/*/fixes.json")]
        return "\n".join(p.read_text(encoding="utf-8") for p in paths if p.is_file() and p.name != ".lock")


class TestRolePipeline(RolePipelineCase):
    @unittest.skipIf(SANDBOX, "this host has an OS sandbox, so GATE 2 can run its commands")
    def test_scaffold_without_a_sandbox_is_unverified(self) -> None:
        self.select()
        self.draft_units()
        self.role("writer", self.scaffold_files, "--unit", SCAFFOLD_UNIT)
        self.role("reviewer", self.scaffold_review, "--unit", SCAFFOLD_UNIT)
        r = self.cli("verify", "--unit", SCAFFOLD_UNIT)
        self.assertEqual(r.returncode, 13, r.stderr + r.stdout)
        self.assertEqual({u["unit_id"]: u["status"] for u in json.loads(r.stdout)["units"]},
                         {SCAFFOLD_UNIT: "unverified"})

    @unittest.skipUnless(SANDBOX, "GATE 2 needs an OS sandbox to pass a unit")
    def test_acquire_to_compare_through_every_stage(self) -> None:
        self.select()
        self.draft_units()
        built = [self.unit(c) for c in BUILD]
        self.assertEqual([u["unit"] for u in self.status()["units"]], [SCAFFOLD_UNIT, *built])
        self.assertEqual({u["state"] for u in self.status()["units"]}, {"handed-off"})
        self.write_scaffold()
        self.write_units()
        board = self.status()
        every = (SCAFFOLD_UNIT, *built)
        self.assertEqual({u["unit"]: u["state"] for u in board["units"]}, {u: "passed" for u in every})
        self.assertEqual((board["active"], [(a["actor"], a["step"], a["unit"]) for a in board["next"]]),
                         ([], [("controller", "report", None)]))
        report = self.must("report")
        outcomes = {row["capability_id"]: row["outcome"] for row in read(Path(report["report"]))["capabilities"]}
        self.assertEqual(outcomes, {"cart": "passed", "receipts": "passed", "reports": "later", "admin": "never"})
        out = self.must("export")
        self.assertEqual((out["status"], out["units"], out["integration"]), ("exported", sorted(built), "passed"))
        self.assertEqual(git(self.dest, "rev-list", "--count", "HEAD"), "1")
        expected = {rel for files in ROLE_CODE.values() for rel in files} | set(ROLE_SCAFFOLD)
        self.assertEqual(set(self.tree(self.dest)),
                         expected | {"capabilities.json", "assets-needed.json", ".recreate/export-record.json"})
        blob = b"\n".join(self.tree(self.dest).values()).decode("utf-8")
        self.assertEqual([m for m in (*SOURCE_MARKERS, str(self.c), str(self.d), "Permission is hereby")
                          if m in blob], [])
        compared = self.run_recreate("compare", str(self.c / "capabilities.json"), str(self.dest / "capabilities.json"),
                                     "--map", str(self.id_map()))
        self.assertEqual(compared.returncode, 0, compared.stderr)
        self.assertEqual(sorted(c["capability_id"] for c in json.loads(compared.stdout)["only_outside"]),
                         ["admin", "reports"])
        inputs = self.clean_inputs()
        self.assertIn(self.out("cart"), inputs)
        self.assertEqual([m for m in (*SOURCE_MARKERS, str(self.c), str(self.d)) if m in inputs], [])


if __name__ == "__main__":
    unittest.main()
