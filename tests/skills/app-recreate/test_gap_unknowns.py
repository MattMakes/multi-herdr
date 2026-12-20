from __future__ import annotations

import json
import unittest
from pathlib import Path

from base import RecreateTestCase, bind, write_files

CART = "cart"
SHOP = "shop"
CART_UNIT = "u-aaaaaaaaaaaa"
SHOP_UNIT = "u-bbbbbbbbbbbb"
GLOBAL_LINE = "The release notes were not read"
CART_LINE = "The retry delay of a failed checkout is not known"
SPEC_LINE = "The order of two coupons on one cart is not known"


def capability(cid: str, unit: str, unknowns: list[str]) -> dict:
    return {
        "capability_id": cid, "clean_id": unit, "title": cid, "summary": f"The {cid} part.", "behaviors": [],
        "acceptance_criteria": [], "depends_on": [], "evidence_files": [], "unknowns": unknowns,
        "asset_slots": [], "decision": "pending",
    }


def spec(unknowns: list) -> dict:
    return {"spec_id": "spec-cart", "unit": {"unit_id": CART_UNIT}, "unknowns": unknowns}


def ledger_of(records: list[dict], task_id: str) -> dict:
    return {"schema_version": 1, "task_id": task_id, "records": records}


def record(n: int, text: str, revisions: int = 1) -> dict:
    rows = [{"revision": k + 1, "at": "2026-01-01T00:00:00+00:00", "by": "analyst",
             "action": "add" if k == 0 else "revise", "text": text, "note": None, "evidence": None}
            for k in range(revisions)]
    return {"unknown_id": f"unk-{n:04d}", "capability_id": CART, "status": "open", "revisions": rows, "seen": []}


class UnknownsTest(RecreateTestCase):
    def setUp(self) -> None:
        super().setUp()
        app = write_files(self.tmp / "app", {"shop/cart.py": "X = 1\n", "shop/main.py": "print(1)\n"})
        self.c = Path(self.ok("acquire", str(app))["task_dir"])
        self.ok("capabilities", "--task", str(self.c))
        self.caps = json.loads((self.c / "capabilities.json").read_text(encoding="utf-8"))
        self.task_id = self.caps.get("task_id") or json.loads((self.c / "task.json").read_text())["task_id"]
        self.set_list([GLOBAL_LINE], [CART_LINE], [])

    def set_list(self, global_lines: list[str], cart: list[str], shop: list[str]) -> None:
        self.caps["unknowns"] = global_lines
        self.caps["capabilities"] = [capability(CART, CART_UNIT, cart), capability(SHOP, SHOP_UNIT, shop)]
        bind(self.c, self.c / "capabilities.json", self.caps)

    def unknowns(self, *args: str):
        return self.run_recreate("unknowns", *args)

    def done(self, *args: str) -> dict:
        r = self.unknowns(*args)
        self.assertEqual(r.returncode, 0, r.stderr)
        return json.loads(r.stdout)

    def refused(self, *args: str) -> str:
        r = self.unknowns(*args)
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        return r.stderr

    def add(self, text: str, *concern: str, by: str = "analyst") -> dict:
        return self.done("add", "--task", str(self.c), "--text", text, "--by", by, *concern)

    def listed(self, *args: str) -> list[str]:
        return [r["unknown_id"] for r in self.done("list", "--task", str(self.c), *args)["records"]]

    def ledger(self) -> dict:
        return json.loads((self.c / "unknowns.json").read_text(encoding="utf-8"))

    def draft(self, unit: str, doc) -> Path:
        body = doc if isinstance(doc, str) else json.dumps(doc)
        return write_files(self.c.parent.parent / "drafts" / self.c.name / "drafts" / unit, {"spec.json": body})

    def handoff(self, unit: str, doc: dict) -> Path:
        k = self.c.parent.parent / "clean" / self.c.name
        return bind(self.c, k / "handoff" / unit / "spec.json", doc)

    def audit(self) -> tuple[int, dict]:
        r = self.unknowns("audit", "--task", str(self.c))
        self.assertIn(r.returncode, (0, 1), r.stderr)
        return r.returncode, json.loads(r.stdout)

    def run_evidence(self, name: str = "run-1") -> Path:
        return bind(self.c, self.c / "runs" / name / "run.json", {"run_id": name, "status": "done"})

    def test_the_command_is_listed(self) -> None:
        r = self.run_recreate("--help")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("unknowns", r.stdout)

    def test_add_writes_a_first_revision_into_a_trusted_ledger(self) -> None:
        rec = self.add(CART_LINE, "--capability", CART)
        self.assertEqual(rec["unknown_id"], "unk-0001")
        self.assertEqual(rec["capability_id"], CART)
        self.assertEqual(rec["status"], "open")
        self.assertEqual([(r["revision"], r["action"], r["by"], r["text"]) for r in rec["revisions"]],
                         [(1, "add", "analyst", CART_LINE)])
        self.assertEqual([s["place"] for s in rec["seen"]], ["capabilities"])
        doc = self.ledger()
        self.assertEqual(self.schema_errors(doc, "unknowns"), [])
        self.assertEqual(doc["task_id"], self.task_id)
        bind_check = self.done("list", "--task", str(self.c))
        self.assertEqual([r["unknown_id"] for r in bind_check["records"]], ["unk-0001"])

    def test_add_without_a_concern_is_task_wide(self) -> None:
        rec = self.add(GLOBAL_LINE)
        self.assertIsNone(rec["capability_id"])
        self.assertEqual([s["place"] for s in rec["seen"]], ["capabilities"])

    def test_add_by_unit_records_the_capability_of_the_unit(self) -> None:
        self.assertEqual(self.add("A new gap", "--unit", SHOP_UNIT)["capability_id"], SHOP)

    def test_add_refuses_an_open_duplicate_but_not_the_same_text_of_another_capability(self) -> None:
        self.add(CART_LINE, "--capability", CART)
        message = self.refused("add", "--task", str(self.c), "--text", "  the RETRY delay of a failed  checkout is "
                               "not known ", "--by", "observer", "--capability", CART)
        self.assertIn("unk-0001", message)
        self.assertEqual(self.add(CART_LINE, "--capability", SHOP)["unknown_id"], "unk-0002")

    def test_add_refuses_a_concern_that_is_not_in_the_capability_list(self) -> None:
        self.assertIn("no-such", self.refused("add", "--task", str(self.c), "--text", "x", "--by", "analyst",
                                              "--capability", "no-such"))
        self.refused("add", "--task", str(self.c), "--text", "x", "--by", "analyst", "--unit", "u-cccccccccccc")
        self.refused("add", "--task", str(self.c), "--text", "x", "--by", "analyst", "--unit", CART_UNIT,
                     "--capability", CART)
        self.refused("add", "--task", str(self.c), "--text", "x", "--by", "stranger")
        self.assertFalse((self.c / "unknowns.json").exists())

    def test_add_refuses_a_text_that_is_empty_too_long_or_not_1_line(self) -> None:
        for text in ("   ", "a" * 4001, "first\nsecond", "tab\there", "bell\x07"):
            with self.subTest(text=text[:10]):
                self.refused("add", "--task", str(self.c), "--text", text, "--by", "analyst")
        self.assertEqual(self.add("a" * 4000)["unknown_id"], "unk-0001")

    def test_revise_keeps_each_revision(self) -> None:
        self.add(CART_LINE, "--capability", CART)
        rec = self.done("revise", "--task", str(self.c), "--id", "unk-0001", "--text", "The retry delay is 1 to 5 s",
                        "--by", "observer", "--note", "seen in 2 runs")
        self.assertEqual([(r["revision"], r["action"], r["text"]) for r in rec["revisions"]],
                         [(1, "add", CART_LINE), (2, "revise", "The retry delay is 1 to 5 s")])
        self.assertEqual(rec["revisions"][1]["note"], "seen in 2 runs")
        self.assertEqual(self.ledger()["records"][0], rec)

    def test_revise_refuses_an_unknown_id_and_the_same_text(self) -> None:
        self.add(CART_LINE, "--capability", CART)
        self.refused("revise", "--task", str(self.c), "--id", "unk-0009", "--text", "y", "--by", "analyst")
        self.refused("revise", "--task", str(self.c), "--id", "unk-0001", "--text", CART_LINE.upper(),
                     "--by", "analyst")

    def test_resolve_needs_trusted_evidence(self) -> None:
        self.add(CART_LINE, "--capability", CART)
        base = ("resolve", "--task", str(self.c), "--id", "unk-0001", "--by", "auditor", "--evidence")
        self.assertIn("run-1", self.refused(*base, "run:run-1"))
        for bad in ("run", "run:", "disk:run-1", "run:../x", "run:" + "a" * 129):
            with self.subTest(evidence=bad):
                self.refused(*base, bad)
        path = self.run_evidence()
        path.write_text('{"run_id": "run-1", "status": "changed"}', encoding="utf-8")
        self.assertIn("changed after", self.refused(*base, "run:run-1"))
        self.assertEqual(self.ledger()["records"][0]["status"], "open")

    def test_resolve_closes_a_record_with_the_digest_of_its_evidence(self) -> None:
        self.add(CART_LINE, "--capability", CART)
        self.run_evidence()
        rec = self.done("resolve", "--task", str(self.c), "--id", "unk-0001", "--by", "auditor",
                        "--evidence", "run:run-1", "--note", "the run shows a 2 s delay")
        self.assertEqual(rec["status"], "resolved")
        last = rec["revisions"][-1]
        self.assertEqual((last["action"], last["text"], last["evidence"]["id"]), ("resolve", CART_LINE, "run:run-1"))
        self.assertRegex(last["evidence"]["sha256"], "^[0-9a-f]{64}$")
        self.refused("resolve", "--task", str(self.c), "--id", "unk-0001", "--by", "auditor", "--evidence", "run:run-1")
        self.refused("revise", "--task", str(self.c), "--id", "unk-0001", "--text", "z", "--by", "auditor")
        self.assertEqual(self.add(CART_LINE, "--capability", CART)["unknown_id"], "unk-0002")

    def test_resolve_refuses_a_verify_record_of_another_unit(self) -> None:
        self.add(CART_LINE, "--capability", CART)
        bind(self.c, self.c / "units" / SHOP_UNIT / "verify.json", {"unit": SHOP_UNIT})
        bind(self.c, self.c / "units" / CART_UNIT / "verify.json", {"unit": CART_UNIT})
        base = ("resolve", "--task", str(self.c), "--id", "unk-0001", "--by", "auditor", "--evidence")
        self.assertIn(SHOP_UNIT, self.refused(*base, f"verify:{SHOP_UNIT}"))
        self.assertEqual(self.done(*base, f"verify:{CART_UNIT}")["status"], "resolved")

    def test_list_filters_by_status_and_concern(self) -> None:
        self.add(CART_LINE, "--capability", CART)
        self.add("Shop gap", "--capability", SHOP)
        self.add(GLOBAL_LINE)
        self.run_evidence()
        self.done("resolve", "--task", str(self.c), "--id", "unk-0002", "--by", "auditor", "--evidence", "run:run-1")
        self.assertEqual(self.listed(), ["unk-0001", "unk-0002", "unk-0003"])
        self.assertEqual(self.listed("--status", "open"), ["unk-0001", "unk-0003"])
        self.assertEqual(self.listed("--status", "resolved"), ["unk-0002"])
        self.assertEqual(self.listed("--capability", SHOP), ["unk-0002"])
        self.assertEqual(self.listed("--unit", CART_UNIT, "--status", "open"), ["unk-0001"])

    def test_list_of_a_task_with_no_ledger_is_empty_and_writes_nothing(self) -> None:
        self.assertEqual(self.done("list", "--task", str(self.c))["records"], [])
        self.assertFalse((self.c / "unknowns.json").exists())

    def test_audit_reports_each_unknown_line_with_no_record(self) -> None:
        self.draft(CART_UNIT, spec([SPEC_LINE]))
        self.handoff(SHOP_UNIT, spec(["Shop spec gap"]))
        code, out = self.audit()
        self.assertEqual(code, 1)
        self.assertEqual(sorted((u["place"], u["capability_id"] or "", u["text"]) for u in out["unrecorded"]),
                         sorted([("capabilities", "", GLOBAL_LINE), ("capabilities", CART, CART_LINE),
                                 ("draft", CART, SPEC_LINE), ("handoff", SHOP, "Shop spec gap")]))
        self.add(GLOBAL_LINE)
        self.add(CART_LINE, "--capability", CART)
        self.add(SPEC_LINE, "--unit", CART_UNIT)
        self.add("Shop spec gap", "--capability", SHOP)
        self.assertEqual(self.audit(), (0, {"unrecorded": [], "disappeared": [], "unreadable": []}))

    def test_audit_reports_an_open_record_that_disappeared_from_a_later_spec(self) -> None:
        self.add(GLOBAL_LINE)
        self.add(CART_LINE, "--capability", CART)
        self.draft(CART_UNIT, spec([SPEC_LINE]))
        self.add(SPEC_LINE, "--capability", CART)
        self.assertEqual(self.audit()[0], 0)
        self.assertIn("draft", [s["place"] for s in self.ledger()["records"][2]["seen"]])
        self.handoff(CART_UNIT, spec([CART_LINE]))
        code, out = self.audit()
        self.assertEqual(code, 1)
        self.assertEqual(out["disappeared"], [{"unknown_id": "unk-0003", "capability_id": CART, "place": "spec"}])
        self.run_evidence()
        self.done("resolve", "--task", str(self.c), "--id", "unk-0003", "--by", "auditor", "--evidence", "run:run-1")
        self.assertEqual(self.audit()[0], 0)

    def test_audit_reports_an_open_record_that_left_the_capability_list(self) -> None:
        self.add(CART_LINE, "--capability", CART)
        self.add("Never listed gap", "--capability", CART)
        self.set_list([GLOBAL_LINE], [], [])
        code, out = self.audit()
        self.assertEqual(code, 1)
        self.assertEqual(out["disappeared"],
                         [{"unknown_id": "unk-0001", "capability_id": CART, "place": "capabilities"}])

    def test_audit_lists_a_draft_that_does_not_parse(self) -> None:
        deep = "[" * 80 + "]" * 80
        for name, body in (("broken", "{not json"), ("shape", spec("one line")), ("deep", f'{{"unknowns": {deep}}}')):
            with self.subTest(case=name):
                self.draft(CART_UNIT, body)
                code, out = self.audit()
                self.assertEqual(code, 1)
                self.assertEqual([(u["place"], u["capability_id"]) for u in out["unreadable"]], [("draft", CART)])

    def test_audit_refuses_a_handoff_spec_changed_after_its_record(self) -> None:
        self.handoff(CART_UNIT, spec([SPEC_LINE])).write_text(json.dumps(spec(["other"])), encoding="utf-8")
        self.assertIn("changed after", self.refused("audit", "--task", str(self.c)))

    def test_a_ledger_changed_after_its_authority_entry_is_refused(self) -> None:
        self.add(CART_LINE, "--capability", CART)
        doc = self.ledger()
        doc["records"][0]["status"] = "resolved"
        (self.c / "unknowns.json").write_text(json.dumps(doc), encoding="utf-8")
        for args in (("list",), ("audit",), ("add", "--text", "x", "--by", "analyst")):
            with self.subTest(action=args[0]):
                self.assertIn("changed after", self.refused(args[0], "--task", str(self.c), *args[1:]))

    def test_a_ledger_with_no_authority_entry_is_refused(self) -> None:
        (self.c / "unknowns.json").write_text(json.dumps(ledger_of([], self.task_id)), encoding="utf-8")
        self.assertIn("no record", self.refused("list", "--task", str(self.c)))

    def test_a_damaged_ledger_is_refused(self) -> None:
        cases = {"not json": b"{", "not an object": b"[]", "schema": json.dumps({"records": "x"}).encode(),
                 "other task": json.dumps(ledger_of([], "another-task")).encode(),
                 "deep": ("[" * 80 + "]" * 80).encode()}
        for name, body in cases.items():
            with self.subTest(case=name):
                bind(self.c, self.c / "unknowns.json", body)
                self.refused("list", "--task", str(self.c))

    def test_the_revision_record_and_size_limits(self) -> None:
        bind(self.c, self.c / "unknowns.json", ledger_of([record(1, "gap", revisions=50)], self.task_id))
        self.assertIn("50", self.refused("revise", "--task", str(self.c), "--id", "unk-0001", "--text", "new",
                                         "--by", "analyst"))
        bind(self.c, self.c / "unknowns.json", ledger_of([record(n, f"gap {n}") for n in range(1, 1001)],
                                                          self.task_id))
        self.assertIn("1000", self.refused("add", "--task", str(self.c), "--text", "one more", "--by", "analyst"))
        big = [record(n, "a" * 4000) for n in range(1, 1001)]
        for r in big:
            r["revisions"][0]["note"] = "b" * 4000
        bind(self.c, self.c / "unknowns.json", ledger_of(big, self.task_id))
        self.assertIn("bytes", self.refused("list", "--task", str(self.c)))


if __name__ == "__main__":
    unittest.main()
