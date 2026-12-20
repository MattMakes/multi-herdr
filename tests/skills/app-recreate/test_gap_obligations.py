from __future__ import annotations

import argparse
import contextlib
import hashlib
import io
import json
import os
import unittest
from pathlib import Path
from unittest import mock

import test_next_verify_audit as gate2_case
from base import RecreateTestCase, bind, shared_state
from intakelib.recreate import authority, cmd_obligations, obligations, state
from test_parallel_roles import CART, STOCK

ORIGIN = "https://shop.fixture.test"
CAPTURE_A = "w-00000000000000a1"
CAPTURE_B = "w-00000000000000b2"
RUN_A = "r-00000000000000c3"
RUN_B = "r-00000000000000d4"
ARGV = ["bin/tally", "--sum", "2", "3"]
CREATED = "2026-12-07T10:00:00Z"
REDACTION = {"redacted": True, "count": 0, "kinds": {}}
EVIDENCE = {"url": ORIGIN + "/", "http": [], "console": [], "navigations": [], "dom": None, "storage": None,
            "screenshot": None}
STREAM = {"bytes": 0, "truncated": False, "tail": "", "redaction": "done"}


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def capability(cid: str, behaviors: list[str], decision: str = "pending", **more) -> dict:
    return {"capability_id": cid, "title": f"Title {cid}", "summary": "A fixture capability.",
            "behaviors": behaviors, "acceptance_criteria": more.get("criteria", []), "depends_on": [],
            "evidence_files": more.get("evidence", []), "unknowns": more.get("unknowns", []),
            "asset_slots": [], "decision": decision}


def capability_list(*caps: dict) -> dict:
    return {"schema_version": 1, "target": {"kind": "web"}, "unknowns": [], "capabilities": list(caps)}


def exchange(seq: int, method: str, url: str, status: int | None, failure: dict | None = None) -> dict:
    return {"seq": seq, "step": None, "method": method, "url": url, "status": status, "mime": "application/json",
            "redirects": [], "request_headers": [], "response_headers": [], "request_body": None,
            "response_body": None, "failure": failure, "redacted": True}


def capture_doc(capture_id: str, task_id: str, transactions: list[dict]) -> dict:
    return {"capture_id": capture_id, "task_id": task_id, "created": CREATED, "source": "har", "origins": [ORIGIN],
            "redaction": dict(REDACTION), "navigations": [], "dom": [], "console": [],
            "storage": {"seeded": None, "snapshots": []}, "http": transactions, "websocket": [], "screenshots": [],
            "scripts": [], "routes": {"discovered": [], "reached": []}, "coverage_unknowns": [], "excluded": 0,
            "dropped": 0}


def step(index: int, action: str, status: str, text: str | None = None) -> dict:
    row = {"index": index, "action": action, "target": "#total", "status": status, "error": None,
           "evidence": None if status == "cancelled" else dict(EVIDENCE)}
    if status == "failed":
        row["error"] = {"code": "assert_failed", "message": "the text differs"}
    if text is not None:
        row["inputs"] = {"selector": "#total", "text": text}
    return row


def scenario_doc(capture_id: str, task_id: str, steps: list[dict]) -> dict:
    failed = any(s["status"] == "failed" for s in steps)
    return {"scenario_id": capture_id, "task_id": task_id, "name": "checkout-total",
            "capture": f"runs/{capture_id}/capture.json", "created": CREATED,
            "status": "failed" if failed else "passed", "steps": steps, "teardown": {"disposed": True},
            "coverage_unknowns": [], "redaction": dict(REDACTION)}


def run_doc(run_id: str, task_id: str, status: str, exit_code: int | None) -> dict:
    return {"run_id": run_id, "task_id": task_id, "mode": "direct", "plan": None, "plan_sha256": None,
            "argv": list(ARGV), "workdir": "cwd", "sandbox": "sandbox-exec", "loopback_ports": [],
            "timeout_seconds": 30, "max_output_bytes": 4096, "started": CREATED, "ended": CREATED,
            "status": status, "exit_code": exit_code, "stdout": {"path": "stdout.log", **STREAM},
            "stderr": {"path": "stderr.log", **STREAM},
            "cleanup": {"status": "clean", "signals": [], "swept": 0, "survivors": 0, "error": None}}


def nested(depth: int) -> bytes:
    return ("[" * depth + "]" * depth).encode()


class EvidenceTask:
    def bind_capabilities(self, *caps: dict) -> Path:
        return bind(self.c, self.c / "capabilities.json", capability_list(*caps))

    def bind_capture(self, capture_id: str, *transactions: dict) -> Path:
        return bind(self.c, self.c / "runs" / capture_id / "capture.json",
                    capture_doc(capture_id, self.task.id, list(transactions)))

    def bind_scenario(self, capture_id: str, *steps: dict) -> Path:
        self.bind_capture(capture_id)
        return bind(self.c, self.c / "runs" / capture_id / "scenario.json",
                    scenario_doc(capture_id, self.task.id, list(steps)))

    def bind_run(self, run_id: str, status: str = "exited", exit_code: int | None = 0) -> Path:
        return bind(self.c, self.c / "runs" / run_id / "run.json", run_doc(run_id, self.task.id, status, exit_code))

    def ledger(self) -> dict:
        body = authority.check(self.task, self.c / "obligations.json")
        return json.loads(body)

    def kind(self, doc: dict, kind: str) -> list[dict]:
        return [o for o in doc["obligations"] if o["kind"] == kind]


class LedgerCase(EvidenceTask, RecreateTestCase):
    def setUp(self) -> None:
        super().setUp()
        self.task = state.create(self.state / "app-recreate")
        self.c = self.task.c
        self.bind_capabilities(capability("price-list", ["The list shows each price."]))

    def obligations(self, expected: int = 3) -> dict:
        r = self.run_recreate("obligations", "--task", str(self.c))
        self.assertEqual(r.returncode, expected, r.stdout + r.stderr)
        doc = self.ledger()
        self.assertEqual(self.schema_errors(doc, "obligations"), [])
        return doc

    def in_process(self) -> int:
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            return cmd_obligations.run(argparse.Namespace(task=str(self.c), json=False))


class HttpObligationTest(LedgerCase):
    def test_an_exchange_gives_1_open_obligation_that_no_unit_covers(self) -> None:
        self.bind_capture(CAPTURE_A, exchange(1, "get", ORIGIN + "/api/items?page=2", 200))
        doc = self.obligations()
        [found] = self.kind(doc, "http")
        self.assertEqual(found["claim"], f"GET {ORIGIN}/api/items answers 200")
        self.assertEqual(found["status"], "open")
        self.assertIn(found["obligation_id"], doc["uncovered"])
        self.assertFalse(doc["complete"])

    def test_the_same_exchange_in_2_captures_gives_1_obligation_with_2_evidence_entries(self) -> None:
        self.bind_capture(CAPTURE_A, exchange(1, "GET", ORIGIN + "/api/items", 200))
        self.bind_capture(CAPTURE_B, exchange(4, "GET", ORIGIN + "/api/items", 200))
        [found] = self.kind(self.obligations(), "http")
        self.assertEqual([e["path"] for e in found["evidence"]],
                         [f"C/runs/{CAPTURE_A}/capture.json", f"C/runs/{CAPTURE_B}/capture.json"])

    def test_an_exchange_without_a_response_is_an_unknown_and_not_an_obligation(self) -> None:
        self.bind_capture(CAPTURE_A, exchange(1, "POST", ORIGIN + "/api/cart", None, {"stage": "loading", "code": "x"}))
        doc = self.obligations()
        self.assertEqual(self.kind(doc, "http"), [])
        self.assertIn("has no complete response", doc["unknowns"][0]["reason"])

    def test_an_exchange_with_another_origin_is_not_an_obligation(self) -> None:
        self.bind_capture(CAPTURE_A, exchange(1, "GET", "https://cdn.other.test/font.woff", 200))
        self.assertEqual(self.kind(self.obligations(), "http"), [])

    def test_a_capability_that_names_the_capture_is_listed_on_its_obligation(self) -> None:
        self.bind_capabilities(capability("price-list", [], evidence=[f"runs/{CAPTURE_A}/capture.json"]))
        self.bind_capture(CAPTURE_A, exchange(1, "GET", ORIGIN + "/api/items", 200))
        [found] = self.kind(self.obligations(), "http")
        self.assertEqual(found["capabilities"], ["price-list"])


class ScenarioObligationTest(LedgerCase):
    def test_a_passed_assert_step_gives_an_open_obligation(self) -> None:
        self.bind_scenario(CAPTURE_A, step(0, "navigate", "passed"), step(1, "assert", "passed", "5.00"))
        [found] = self.kind(self.obligations(), "assert")
        self.assertEqual((found["status"], found["observed"]), ("open", ["passed"]))

    def test_an_assert_that_passes_in_1_run_and_fails_in_another_is_contradicted(self) -> None:
        self.bind_scenario(CAPTURE_A, step(0, "assert", "passed", "5.00"))
        self.bind_scenario(CAPTURE_B, step(0, "assert", "failed", "5.00"))
        doc = self.obligations()
        [found] = self.kind(doc, "assert")
        self.assertEqual((found["status"], found["observed"]), ("contradicted", ["failed", "passed"]))
        self.assertEqual(doc["summary"]["contradicted"], 1)

    def test_an_assert_that_fails_in_each_run_is_an_unknown(self) -> None:
        self.bind_scenario(CAPTURE_A, step(0, "assert", "failed", "5.00"))
        doc = self.obligations()
        self.assertEqual(self.kind(doc, "assert"), [])
        self.assertTrue(any("failed this assert in each run" in u["reason"] for u in doc["unknowns"]))

    def test_a_cancelled_assert_step_is_an_unknown(self) -> None:
        self.bind_scenario(CAPTURE_A, step(0, "navigate", "failed"), step(1, "assert", "cancelled", "5.00"))
        self.assertTrue(any("was cancelled" in u["reason"] for u in self.obligations()["unknowns"]))

    def test_a_scenario_without_an_assert_step_is_an_unknown(self) -> None:
        self.bind_scenario(CAPTURE_A, step(0, "navigate", "passed"))
        self.assertTrue(any("has no assert step" in u["reason"] for u in self.obligations()["unknowns"]))


class RunObligationTest(LedgerCase):
    def test_a_run_gives_an_obligation_on_its_exit_code(self) -> None:
        self.bind_run(RUN_A, exit_code=0)
        [found] = self.kind(self.obligations(), "run")
        self.assertEqual((found["status"], found["observed"]), ("open", ["exit 0"]))

    def test_2_runs_of_1_command_with_different_exit_codes_are_contradicted(self) -> None:
        self.bind_run(RUN_A, exit_code=0)
        self.bind_run(RUN_B, exit_code=4)
        [found] = self.kind(self.obligations(), "run")
        self.assertEqual((found["status"], found["observed"]), ("contradicted", ["exit 0", "exit 4"]))

    def test_a_run_that_timed_out_is_an_unknown(self) -> None:
        self.bind_run(RUN_A, status="timeout", exit_code=None)
        doc = self.obligations()
        self.assertEqual(self.kind(doc, "run"), [])
        self.assertTrue(any("ended timeout" in u["reason"] for u in doc["unknowns"]))


class CapabilityObligationTest(LedgerCase):
    def test_a_behavior_gives_an_open_obligation_of_its_capability(self) -> None:
        [found] = self.kind(self.obligations(), "behavior")
        self.assertEqual((found["claim"], found["capabilities"]), ("The list shows each price.", ["price-list"]))

    def test_a_behavior_that_a_2nd_capability_repeats_is_a_duplicate(self) -> None:
        self.bind_capabilities(capability("price-list", ["The list shows each price."]),
                               capability("sale-list", ["The list  shows each PRICE."]))
        found = {o["capabilities"][0]: o for o in self.kind(self.obligations(), "behavior")}
        first, second = found["price-list"], found["sale-list"]
        self.assertEqual((first["status"], second["status"]), ("open", "duplicate"))
        self.assertEqual(second["duplicate_of"], first["obligation_id"])

    def test_a_later_capability_gives_no_obligation(self) -> None:
        self.bind_capabilities(capability("price-list", ["The list shows each price."], decision="later"),
                               capability("cart", ["The cart sums the lines."]))
        self.assertEqual([o["capabilities"] for o in self.kind(self.obligations(), "behavior")], [["cart"]])

    def test_a_capability_unknown_keeps_the_ledger_open(self) -> None:
        self.bind_capabilities(capability("price-list", [], unknowns=["The rounding rule is not known."]))
        doc = self.obligations()
        self.assertEqual(doc["unknowns"][0]["reason"], "price-list: The rounding rule is not known.")

    def test_a_task_without_evidence_is_open_with_an_unknown(self) -> None:
        self.bind_capabilities(capability("price-list", []))
        doc = self.obligations()
        self.assertEqual(doc["obligations"], [])
        self.assertEqual(doc["unknowns"][0]["reason"], "the evidence gives no obligation")


class RefusalTest(LedgerCase):
    def test_a_capture_changed_after_its_authority_entry_is_refused(self) -> None:
        path = self.bind_capture(CAPTURE_A, exchange(1, "GET", ORIGIN + "/api/items", 200))
        path.write_text(path.read_text(encoding="utf-8").replace("200", "201"), encoding="utf-8")
        r = self.run_recreate("obligations", "--task", str(self.c))
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("changed after the recreate step", r.stderr)
        self.assertFalse((self.c / "obligations.json").exists())

    def test_a_capability_list_changed_after_its_authority_entry_is_refused(self) -> None:
        path = self.c / "capabilities.json"
        path.write_text(path.read_text(encoding="utf-8") + " ", encoding="utf-8")
        self.assertEqual(self.run_recreate("obligations", "--task", str(self.c)).returncode, 2)

    def test_a_task_without_a_capability_list_is_refused(self) -> None:
        bind(self.c, self.c / "capabilities.json", None)
        r = self.run_recreate("obligations", "--task", str(self.c))
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("run recreate capabilities first", r.stderr)

    def test_an_unrecorded_capture_is_not_evidence(self) -> None:
        folder = self.c / "runs" / CAPTURE_A
        folder.mkdir(parents=True)
        doc = capture_doc(CAPTURE_A, self.task.id, [exchange(1, "GET", ORIGIN + "/api/items", 200)])
        (folder / "capture.json").write_text(json.dumps(doc), encoding="utf-8")
        self.assertEqual(self.kind(self.obligations(), "http"), [])


class DamagedInputTest(LedgerCase):
    def test_a_recorded_capture_that_is_not_json_is_an_unknown(self) -> None:
        bind(self.c, self.c / "runs" / CAPTURE_A / "capture.json", b"{not json")
        doc = self.obligations()
        self.assertEqual(doc["unknowns"][0]["path"], f"C/runs/{CAPTURE_A}/capture.json")

    def test_a_recorded_capture_that_nests_too_deep_is_an_unknown(self) -> None:
        bind(self.c, self.c / "runs" / CAPTURE_A / "capture.json", nested(200))
        self.assertIn("nests deeper", self.obligations()["unknowns"][0]["reason"])

    def test_a_recorded_run_that_fails_its_schema_is_an_unknown(self) -> None:
        bind(self.c, self.c / "runs" / RUN_A / "run.json", {"run_id": RUN_A})
        self.assertIn("observation-run", self.obligations()["unknowns"][0]["reason"])

    def test_a_recorded_capture_of_another_task_is_an_unknown(self) -> None:
        bind(self.c, self.c / "runs" / CAPTURE_A / "capture.json", capture_doc(CAPTURE_A, "other-task", []))
        self.assertIn("another task", self.obligations()["unknowns"][0]["reason"])


class LimitTest(LedgerCase):
    def test_a_capture_over_the_size_limit_is_an_unknown(self) -> None:
        self.bind_capture(CAPTURE_A, exchange(1, "GET", ORIGIN + "/api/items", 200))
        with mock.patch.object(obligations, "MAX_EVIDENCE_BYTES", 100):
            self.assertEqual(self.in_process(), 3)
        self.assertIn("over the limit of 100 bytes", self.ledger()["unknowns"][0]["reason"])

    def test_evidence_records_over_the_limit_give_1_unknown(self) -> None:
        self.bind_run(RUN_A)
        self.bind_run(RUN_B)
        with mock.patch.object(obligations, "MAX_RECORDS", 1):
            self.in_process()
        doc = self.ledger()
        self.assertEqual(len(doc["inputs"]), 2)
        self.assertIn("1 more evidence record", doc["unknowns"][-1]["reason"])

    def test_obligations_over_the_limit_give_1_unknown(self) -> None:
        self.bind_capture(CAPTURE_A, exchange(1, "GET", ORIGIN + "/a", 200), exchange(2, "GET", ORIGIN + "/b", 200))
        with mock.patch.object(obligations, "MAX_OBLIGATIONS", 2):
            self.in_process()
        doc = self.ledger()
        self.assertEqual(len(doc["obligations"]), 2)
        self.assertIn("1 more obligation", doc["unknowns"][-1]["reason"])

    def test_unknowns_over_the_limit_give_1_last_unknown(self) -> None:
        failure = {"stage": "loading", "code": "x"}
        self.bind_capture(CAPTURE_A, *[exchange(n, "GET", f"{ORIGIN}/{n}", None, failure) for n in range(1, 5)])
        with mock.patch.object(obligations, "MAX_UNKNOWNS", 2):
            self.in_process()
        reasons = [u["reason"] for u in self.ledger()["unknowns"]]
        self.assertEqual(len(reasons), 3)
        self.assertIn("2 more unknown", reasons[-1])

    def test_evidence_rows_over_the_limit_are_counted_but_not_listed(self) -> None:
        self.bind_capture(CAPTURE_A, exchange(1, "GET", ORIGIN + "/api/items", 200))
        self.bind_capture(CAPTURE_B, exchange(1, "GET", ORIGIN + "/api/items", 200))
        with mock.patch.object(obligations, "MAX_EVIDENCE_ROWS", 1):
            self.in_process()
        [found] = self.kind(self.ledger(), "http")
        self.assertEqual((len(found["evidence"]), found["evidence_count"]), (1, 2))

    def test_a_long_unknown_reason_is_cut_to_the_limit(self) -> None:
        self.bind_capabilities(capability("price-list", [], unknowns=["y" * 900]))
        with mock.patch.object(obligations, "MAX_REASON_CHARS", 50):
            self.in_process()
        self.assertEqual(len(self.ledger()["unknowns"][0]["reason"]), 50)

    def test_a_long_claim_is_cut_to_the_limit(self) -> None:
        self.bind_capabilities(capability("price-list", ["x" * 900]))
        [found] = self.kind(self.obligations(), "behavior")
        self.assertEqual(len(found["claim"]), obligations.MAX_CLAIM_CHARS)


class OwnerCase(EvidenceTask, gate2_case.Gate2NextCase):
    def setUp(self) -> None:
        super().setUp()
        self.owner_ready()

    @shared_state
    def owner_ready(self) -> None:
        self.scaffold_passed()
        self.write_unit(CART)
        self.review_unit(CART, "pass")
        self.clock(gate2_case.T3)
        self.record(CART, "passed", gate2_case.T3)
        self.bind_run(RUN_A, exit_code=0)
        self.bind_run(RUN_B, exit_code=0)
        self.run_id = self.only_obligation()["obligation_id"]

    def obligations(self, expected: int = 3) -> dict:
        r = self.cli("obligations", "--task", self.c)
        self.assertEqual(r.returncode, expected, r.stdout + r.stderr)
        doc = self.ledger()
        self.assertEqual(self.schema_errors(doc, "obligations"), [])
        return doc

    def only_obligation(self, expected: int = 3) -> dict:
        [found] = self.obligations(expected)["obligations"]
        return found

    def claims(self, unit: str, claims: list[dict] | bytes) -> Path:
        path = self.d / "drafts" / unit / "claims.json"
        body = claims if isinstance(claims, bytes) else json.dumps({"schema_version": 1, "unit": unit,
                                                                     "claims": claims}).encode()
        path.write_bytes(body)
        return path

    def claim(self, unit: str, tests: list[str], obligation_id: str | None = None) -> Path:
        return self.claims(unit, [{"obligation_id": obligation_id or self.run_id, "tests": tests}])


class OwnerTest(OwnerCase):
    def test_1_claim_with_a_spec_test_and_a_current_pass_closes_the_obligation(self) -> None:
        claims = self.claim(CART, ["b1"])
        doc = self.obligations(0)
        [found] = doc["obligations"]
        spec = authority.check(self.task, self.k / "handoff" / CART / "spec.json")
        verify = authority.check(self.task, self.c / "units" / CART / "verify.json")
        self.assertEqual(found["status"], "closed")
        self.assertEqual(found["owner"], {"unit": CART, "tests": ["b1"], "spec_sha256": sha256(spec),
                                          "claims_sha256": sha256(claims.read_bytes()),
                                          "verifier_sha256": sha256(verify)})
        self.assertTrue(doc["complete"])

    def test_a_claim_of_a_unit_without_a_gate2_pass_is_owned(self) -> None:
        self.claim(STOCK, ["b1"])
        found = self.only_obligation()
        self.assertEqual((found["status"], found["owner"]["unit"], found["owner"]["verifier_sha256"]),
                         ("owned", STOCK, None))

    def test_a_pass_that_is_no_longer_current_does_not_close(self) -> None:
        self.claim(CART, ["b1"])
        self.out(CART).write_text("def run():\n    return 2\n", encoding="utf-8")
        self.assertEqual(self.only_obligation()["status"], "owned")

    def test_a_test_id_that_the_handed_off_spec_lacks_keeps_the_obligation_open(self) -> None:
        self.claim(CART, ["b9"])
        found = self.only_obligation()
        self.assertEqual(found["status"], "open")
        self.assertIn("b9", found["problems"][0])

    def test_2_units_that_claim_1_obligation_keep_it_open(self) -> None:
        self.claim(CART, ["b1"])
        self.claim(STOCK, ["b1"])
        found = self.only_obligation()
        self.assertEqual(found["status"], "open")
        self.assertIn("2 units claim it", found["problems"][0])

    def test_a_claim_of_an_obligation_that_is_not_in_the_ledger_is_a_problem(self) -> None:
        self.claim(CART, ["b1"], "o-0000000000000000")
        doc = self.obligations()
        self.assertIn("o-0000000000000000", doc["problems"][0])

    def test_a_damaged_claims_file_is_a_problem_and_claims_nothing(self) -> None:
        self.claims(CART, b"{")
        doc = self.obligations()
        self.assertEqual(doc["obligations"][0]["status"], "open")
        self.assertIn("claims.json", doc["problems"][0])

    def test_a_claims_file_of_another_unit_is_a_problem(self) -> None:
        path = self.claim(STOCK, ["b1"])
        os.replace(path, self.d / "drafts" / CART / "claims.json")
        self.assertIn("names unit", self.obligations()["problems"][0])

    def test_a_claims_file_that_is_a_link_is_a_problem(self) -> None:
        target = self.claim(STOCK, ["b1"])
        os.replace(target, self.tmp / "elsewhere.json")
        (self.d / "drafts" / STOCK / "claims.json").symlink_to(self.tmp / "elsewhere.json")
        doc = self.obligations()
        self.assertEqual(doc["obligations"][0]["status"], "open")
        self.assertIn("claims.json", doc["problems"][0])

    def test_a_claims_file_over_the_size_limit_is_a_problem(self) -> None:
        self.claim(CART, ["b1"])
        with mock.patch.object(obligations, "MAX_CLAIMS_BYTES", 10):
            out = io.StringIO()
            with contextlib.redirect_stdout(out), contextlib.redirect_stderr(io.StringIO()):
                cmd_obligations.run(argparse.Namespace(task=str(self.c), json=False))
        self.assertIn("larger than 10 bytes", self.ledger()["problems"][0])

    def test_a_handed_off_spec_changed_after_its_authority_entry_is_refused(self) -> None:
        self.claim(CART, ["b1"])
        spec = self.k / "handoff" / CART / "spec.json"
        spec.write_text(spec.read_text(encoding="utf-8").replace("Order totals", "Order sums"), encoding="utf-8")
        r = self.cli("obligations", "--task", self.c)
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("changed after the recreate step", r.stderr)

    def test_a_contradicted_obligation_is_not_closed_by_a_claim(self) -> None:
        self.bind_run(RUN_B, exit_code=5)
        found = self.only_obligation()
        self.claim(CART, ["b1"], found["obligation_id"])
        found = self.only_obligation()
        self.assertEqual(found["status"], "contradicted")
        self.assertIn("contradicted", found["problems"][0])


if __name__ == "__main__":
    unittest.main()
