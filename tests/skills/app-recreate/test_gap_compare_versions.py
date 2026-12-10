from __future__ import annotations

import json
import sys
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))

from base import RecreateTestCase, bind, write_files  # noqa: E402

OLD_APP = {
    "shop/__init__.py": "",
    "shop/cart.py": "TOTAL = 1\n",
    "shop/price.py": "RATE = 2\n",
    "shop/main.py": "from .cart import TOTAL\n",
}
NEW_APP = {
    "shop/__init__.py": "",
    "shop/cart.py": "TOTAL = 3\n",
    "shop/tax.py": "LEVEL = 4\n",
    "shop/main.py": "from .cart import TOTAL\nfrom .tax import LEVEL\n",
}
CAPTURE_A = "w-00000000000000a1"
CAPTURE_B = "w-00000000000000b2"


def exchange(method: str, url: str, status: int | None) -> dict:
    return {"seq": 1, "step": 0, "method": method, "url": url, "status": status, "mime": None, "redirects": [],
            "request_headers": [], "response_headers": [], "request_body": None, "response_body": None,
            "redacted": True}


def nested(depth: int) -> dict:
    doc: dict = {"leaf": 1}
    for _ in range(depth):
        doc = {"next": doc}
    return doc


class CompareVersionsTest(RecreateTestCase):
    def acquired(self, files: dict[str, str]) -> Path:
        app = write_files(self.tmp / f"app-{len(list(self.tmp.glob('app-*')))}", files)
        return Path(self.ok("acquire", str(app))["task_dir"])

    def graphed(self, c: Path) -> Path:
        self.ok("capabilities", "--task", str(c))
        r = self.run_recreate("graph", "--task", str(c))
        self.assertEqual(r.returncode, 0, r.stderr)
        return c

    def pair(self) -> tuple[Path, Path]:
        return self.acquired(NEW_APP), self.acquired(OLD_APP)

    def compare(self, new: Path, old: Path, *extra: str):
        return self.run_recreate("compare-versions", "--task", str(new), "--old", str(old), *extra)

    def record(self, new: Path, old: Path, *extra: str) -> dict:
        r = self.compare(new, old, *extra)
        self.assertEqual(r.returncode, 0, r.stderr)
        doc = json.loads((new / "compare-versions.json").read_text(encoding="utf-8"))
        self.assertEqual(self.schema_errors(doc, "compare-versions"), [])
        return doc

    def capture(self, c: Path, cid: str, **over) -> Path:
        doc = {"capture_id": cid, "task_id": c.name, "created": "2026-01-01T00:00:00Z", "source": "live",
               "origins": [], "redaction": {"redacted": True, "count": 0, "kinds": {}}, "navigations": [],
               "dom": [], "console": [], "storage": {"seeded": None, "snapshots": []}, "http": [],
               "websocket": [], "screenshots": [], "scripts": [], "routes": {"discovered": [], "reached": []},
               "coverage_unknowns": [], "excluded": 0, "dropped": 0, **over}
        path = c / "runs" / cid / "capture.json"
        path.parent.mkdir(parents=True, exist_ok=True)
        return bind(c, path, doc)

    def inventory(self, c: Path) -> dict:
        return json.loads((c / "inventory.json").read_text(encoding="utf-8"))

    def rebind_inventory(self, c: Path, change) -> None:
        doc = self.inventory(c)
        change(doc)
        bind(c, c / "inventory.json", doc)

    def test_inventory_reports_added_removed_changed_and_unchanged_files(self):
        new, old = self.pair()
        inv = self.record(new, old)["inventory"]
        self.assertEqual(inv["status"], "compared")
        self.assertEqual(inv["added"], ["shop/tax.py"])
        self.assertEqual(inv["removed"], ["shop/price.py"])
        self.assertEqual([c["path"] for c in inv["changed"]], ["shop/cart.py", "shop/main.py"])
        self.assertEqual(inv["unchanged"], 1)
        self.assertEqual(inv["unknown"], [])

    def test_the_record_is_trusted_and_names_both_tasks(self):
        new, old = self.pair()
        doc = self.record(new, old)
        from intakelib.recreate import authority, state

        body = authority.check(state.load(str(new)), new / "compare-versions.json")
        self.assertEqual(json.loads(body), doc)
        self.assertEqual((doc["task_id"], doc["old_task_id"]), (new.name, old.name))

    def test_stdout_is_a_summary_and_json_prints_the_record(self):
        new, old = self.pair()
        brief = json.loads(self.compare(new, old).stdout)
        self.assertEqual(brief["files_added"], 1)
        full = json.loads(self.compare(new, old, "--json").stdout)
        self.assertIn("inventory", full)

    def test_a_file_absent_from_an_incomplete_inventory_is_unknown_not_added(self):
        new, old = self.pair()
        self.rebind_inventory(old, lambda d: d["coverage"].update(complete=False))
        inv = self.record(new, old)["inventory"]
        self.assertEqual(inv["added"], [])
        self.assertIn({"path": "shop/tax.py", "reason": "the inventory of the old version is incomplete"},
                      inv["unknown"])
        self.assertFalse(inv["complete"])

    def test_a_file_that_one_version_did_not_read_is_unknown_not_unchanged(self):
        new, old = self.pair()
        self.rebind_inventory(old, lambda d: [f.update(sha256=None) for f in d["files"] if f["path"] == "shop/__init__.py"])
        inv = self.record(new, old)["inventory"]
        self.assertEqual(inv["unchanged"], 0)
        self.assertEqual([u["path"] for u in inv["unknown"]], ["shop/__init__.py"])

    def test_a_file_in_the_unread_list_of_the_other_version_is_unknown(self):
        new, old = self.pair()
        self.rebind_inventory(old, lambda d: d["coverage"]["unread"].append("shop/tax.py"))
        inv = self.record(new, old)["inventory"]
        self.assertEqual(inv["added"], [])
        self.assertEqual(inv["unknown"][0]["reason"], "shop/tax.py was not read in the old version")

    def test_graph_reports_the_import_edges_that_changed(self):
        new, old = self.graphed(self.acquired(NEW_APP)), self.graphed(self.acquired(OLD_APP))
        graph = self.record(new, old)["graph"]
        self.assertEqual(graph["status"], "compared")
        self.assertEqual(graph["edges_added"], [{"from": "shop/main.py", "to": "shop/tax.py"}])
        self.assertEqual(graph["edges_removed"], [])
        self.assertIn("shop/tax.py", [u["path"] for u in graph["unknown"]])

    def test_a_graph_missing_in_one_version_is_unknown(self):
        new, old = self.graphed(self.acquired(NEW_APP)), self.acquired(OLD_APP)
        graph = self.record(new, old)["graph"]
        self.assertEqual(graph["status"], "unknown")
        self.assertEqual(graph["reason"], "graph.json is missing in the old version")
        self.assertEqual(graph["edges_added"], [])

    def test_web_evidence_is_compared_by_path_across_origins(self):
        new, old = self.pair()
        self.capture(new, CAPTURE_A, routes={"discovered": ["https://b.example.invalid/cart"], "reached": []},
                     http=[exchange("GET", "https://b.example.invalid/api/items", 200)])
        self.capture(old, CAPTURE_B, routes={"discovered": ["https://a.example.invalid/cart"], "reached": []},
                     http=[exchange("GET", "https://a.example.invalid/api/items", 404)])
        web = self.record(new, old)["web"]
        self.assertEqual(web["status"], "compared")
        self.assertEqual(web["only_new"], ["http GET /api/items 200"])
        self.assertEqual(web["only_old"], ["http GET /api/items 404"])
        self.assertEqual(web["in_both"], 1)
        self.assertTrue(web["complete"])

    def test_web_is_unknown_when_one_version_has_no_capture(self):
        new, old = self.pair()
        self.capture(new, CAPTURE_A)
        web = self.record(new, old)["web"]
        self.assertEqual(web["status"], "unknown")
        self.assertEqual(web["reason"], "the old version has no web capture")

    def test_a_capture_with_coverage_unknowns_makes_web_incomplete(self):
        new, old = self.pair()
        self.capture(new, CAPTURE_A, coverage_unknowns=[{"kind": "route", "value": "/x", "reason": "not reached"}])
        self.capture(old, CAPTURE_B)
        self.assertFalse(self.record(new, old)["web"]["complete"])

    def test_other_records_ignore_task_ids_and_report_changes(self):
        new, old = self.pair()
        bind(new, new / "facts.json", {"task_id": new.name, "count": 1})
        bind(old, old / "facts.json", {"task_id": old.name, "count": 1})
        bind(new, new / "sweep" / "more.json", {"count": 2})
        bind(old, old / "sweep" / "more.json", {"count": 3})
        rows = {r["path"]: r["status"] for r in self.record(new, old)["records"]}
        self.assertEqual(rows["facts.json"], "unchanged")
        self.assertEqual(rows["sweep/more.json"], "changed")

    def test_a_record_of_one_version_only_is_unknown(self):
        new, old = self.pair()
        bind(new, new / "facts.json", {"count": 1})
        rows = {r["path"]: r for r in self.record(new, old)["records"]}
        self.assertEqual(rows["facts.json"]["status"], "unknown")
        self.assertEqual(rows["facts.json"]["reason"], "facts.json is missing in the old version")

    def test_an_input_over_the_read_limit_is_unknown(self):
        new, old = self.pair()
        doc = self.record(new, old, "--max-read-bytes", "16")
        self.assertEqual(doc["inventory"]["status"], "unknown")
        self.assertIn("the read limit", doc["inventory"]["reason"])
        self.assertEqual(doc["inventory"]["unchanged"], 0)

    def test_a_read_limit_below_1_is_refused(self):
        new, old = self.pair()
        self.assertEqual(self.compare(new, old, "--max-read-bytes", "0").returncode, 2)

    def test_the_same_task_twice_is_refused(self):
        new = self.acquired(NEW_APP)
        r = self.compare(new, new)
        self.assertEqual(r.returncode, 2)
        self.assertIn("the same task", r.stderr)
        self.assertFalse((new / "compare-versions.json").exists())

    def test_a_folder_that_is_not_a_task_is_refused(self):
        new = self.acquired(NEW_APP)
        other = self.tmp / "not-a-task"
        other.mkdir()
        self.assertEqual(self.compare(new, other).returncode, 2)

    def test_an_input_changed_after_its_record_is_refused(self):
        new, old = self.pair()
        path = old / "inventory.json"
        path.write_text(path.read_text(encoding="utf-8").replace("shop/price.py", "shop/other.py"), encoding="utf-8")
        r = self.compare(new, old)
        self.assertEqual(r.returncode, 2)
        self.assertIn("changed after the recreate step", r.stderr)
        self.assertFalse((new / "compare-versions.json").exists())

    def test_a_file_without_an_authority_record_is_refused(self):
        new, old = self.pair()
        path = new / "runs" / CAPTURE_A / "capture.json"
        path.parent.mkdir(parents=True)
        path.write_text("{}", encoding="utf-8")
        r = self.compare(new, old)
        self.assertEqual(r.returncode, 2)
        self.assertIn("no record in the authority root", r.stderr)

    def test_a_damaged_input_is_refused(self):
        new, old = self.pair()
        bind(old, old / "inventory.json", b"{not json")
        r = self.compare(new, old)
        self.assertEqual(r.returncode, 2)
        self.assertIn("is not valid JSON", r.stderr)

    def test_an_input_that_fails_its_schema_is_refused(self):
        new, old = self.pair()
        self.capture(new, CAPTURE_A, http="not a list")
        self.capture(old, CAPTURE_B)
        r = self.compare(new, old)
        self.assertEqual(r.returncode, 2)
        self.assertIn("web-capture.schema.json", r.stderr)

    def test_an_input_that_nests_too_deep_is_refused(self):
        new, old = self.pair()
        bind(new, new / "facts.json", nested(80))
        bind(old, old / "facts.json", nested(80))
        r = self.compare(new, old)
        self.assertEqual(r.returncode, 2)
        self.assertIn("nests deeper", r.stderr)

    def test_a_changed_earlier_compare_record_does_not_block_a_new_run(self):
        new, old = self.pair()
        self.record(new, old)
        (new / "compare-versions.json").write_text("{}", encoding="utf-8")
        self.assertEqual(self.record(new, old)["old_task_id"], old.name)


if __name__ == "__main__":
    unittest.main()
