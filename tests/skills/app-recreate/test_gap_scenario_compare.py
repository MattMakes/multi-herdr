from __future__ import annotations

import copy
import hashlib
import json
import unittest
from pathlib import Path

from base import RecreateTestCase, bind

TASK_ID = "20261209-100000-a1b2c3"
OUTSIDE = "https://shop.example.test"
INSIDE = "http://127.0.0.1:8080"
NAME = "cart"
CLEAN_ID = "u-0a1b2c3d4e5f"
REF_ID, CAND_ID, TWIN_ID = "w-1000000000000001", "w-2000000000000002", "w-3000000000000003"
REF_CAPTURE, CAND_CAPTURE, TWIN_CAPTURE = REF_ID, CAND_ID, TWIN_ID
SHOT_A = "a" * 64
SHOT_B = "b" * 64
REDACTION = {"redacted": True, "count": 0, "kinds": {}}
INVENTORY = {"task_id": TASK_ID, "source": {"kind": "web", "input": OUTSIDE, "url": OUTSIDE, "ref": None,
                                            "commit": None, "archive_sha256": None}, "files": []}
FINGERPRINTS = {"shingle_k": 5, "sample_mod": 4, "identifiers": [], "shingles": [],
                "coverage": {"complete": True, "truncated": False, "omitted": [],
                             "fingerprinted": [f"runs/{i}/capture.json" for i in (REF_ID, CAND_ID, TWIN_ID)]}}
MANIFEST = {"task_id": TASK_ID, "skill": "app-recreate", "created": "2026-12-09T10:00:00+00:00", "phase": "gate1",
            "web": {"origin": OUTSIDE, "allowed_origins": [OUTSIDE, INSIDE]}}
DOM_ASSERT = {"selector": "#total", "text": "Total 3"}


def body(value) -> dict | None:
    if value is None:
        return None
    text = value if isinstance(value, str) else json.dumps(value)
    return {"text": text, "bytes": len(text), "truncated": False, "binary": False}


def tx(seq: int, step: int, url: str, response, mime: str = "application/json", method: str = "GET") -> dict:
    return {"seq": seq, "step": step, "method": method, "url": url, "status": 200, "mime": mime, "redirects": [],
            "request_headers": [{"name": "Accept", "value": "*/*"}], "response_headers": [],
            "request_body": None, "response_body": body(response), "redacted": True}


def api_calls(origin: str, start: int = 1) -> list[dict]:
    return [tx(start, 0, f"{origin}/api/cart?b=2&a=1", {"items": 2, "total": 3}),
            tx(start + 1, 0, f"{origin}/api/user", {"name": "Ada"})]


def text_node(depth: int, text: str) -> dict:
    return {"depth": depth, "name": "#text", "attrs": {}, "text": text}


def element(depth: int, name: str, **attrs: str) -> dict:
    return {"depth": depth, "name": name, "attrs": dict(attrs), "text": None}


def page_nodes(total: str = "Total 3", label: str = "Pay", script: str = "var a = 1;") -> list[dict]:
    return [element(0, "html"), element(1, "button", **{"aria-label": label}), text_node(2, total),
            element(1, "script"), text_node(2, script)]


def dom_row(seq: int, step: int, origin: str, nodes: list[dict], truncated: bool = False) -> dict:
    return {"seq": seq, "step": step, "url": f"{origin}/cart", "nodes": nodes, "truncated": truncated}


def shot_row(capture_id: str, seq: int, step: int, digest: str) -> dict:
    return {"seq": seq, "step": step, "path": f"runs/{capture_id}/shots/{seq}.png", "sha256": digest,
            "width": 10, "height": 10, "error": None}


def capture(capture_id: str, origin: str, http: list[dict], dom: list[dict], shots=()) -> dict:
    return {"capture_id": capture_id, "task_id": TASK_ID, "created": "2026-12-09T10:00:00Z", "source": "live",
            "origins": [OUTSIDE, INSIDE], "redaction": REDACTION, "navigations": [], "dom": dom, "console": [],
            "storage": {"seeded": None, "snapshots": []}, "http": http, "websocket": [],
            "screenshots": list(shots), "scripts": [], "routes": {"discovered": [], "reached": []},
            "coverage_unknowns": [], "excluded": 0, "dropped": 0}


def evidence(http=(), dom: int | None = None, shot: int | None = None) -> dict:
    return {"url": None, "http": list(http), "console": [], "navigations": [], "dom": dom, "storage": None,
            "screenshot": shot}


def step(index: int, action: str, inputs: dict, proof: dict | None) -> dict:
    return {"index": index, "action": action, "target": None, "inputs": inputs,
            "status": "passed" if proof else "cancelled", "error": None, "evidence": proof}


def run_steps(origin: str, http=(1, 2), shot: int | None = None) -> list[dict]:
    return [step(0, "navigate", {"url": f"{origin}/cart"}, evidence(http, dom=1)),
            step(1, "assert", dict(DOM_ASSERT), evidence(dom=2, shot=shot))]


def scenario(scenario_id: str, capture_id: str, steps: list[dict], name: str = NAME) -> dict:
    return {"scenario_id": scenario_id, "task_id": TASK_ID, "name": name, "capture": f"runs/{capture_id}/capture.json",
            "created": "2026-12-09T10:00:00Z", "status": "passed", "steps": steps, "teardown": {"disposed": True},
            "coverage_unknowns": [], "redaction": REDACTION}


def outside_capture(capture_id: str = REF_CAPTURE, **page) -> dict:
    http = [*api_calls(OUTSIDE), tx(3, 0, f"{OUTSIDE}/static/app.js", "var a;", "text/javascript")]
    dom = [dom_row(1, 0, OUTSIDE, page_nodes()), dom_row(2, 1, OUTSIDE, page_nodes(**page))]
    return capture(capture_id, OUTSIDE, http, dom)


def inside_capture(**page) -> dict:
    http = [tx(5, 0, f"{INSIDE}/assets/main.js", "let b;", "text/javascript"), *reversed(api_calls(INSIDE, 6))]
    dom = [dom_row(1, 0, INSIDE, page_nodes(script="let b = 2;")), dom_row(2, 1, INSIDE, page_nodes(**page))]
    return capture(CAND_CAPTURE, INSIDE, http, dom)


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


class CompareTestCase(RecreateTestCase):
    def setUp(self) -> None:
        super().setUp()
        base = self.state / "app-recreate"
        self.c = base / "contaminated" / TASK_ID
        self.d = base / "drafts" / TASK_ID
        self.k = base / "clean" / TASK_ID
        for sub in (self.c / "runs", self.d / "drafts", self.k / "handoff"):
            sub.mkdir(parents=True)
        (self.c / "task.json").write_text(json.dumps(MANIFEST), encoding="utf-8")
        bind(self.c, self.c / "inventory.json", INVENTORY)
        bind(self.c, self.c / "fingerprints.json", FINGERPRINTS)
        bind(self.c, self.c / "capabilities.json", {
            "schema_version": 1, "target": {"kind": "web"}, "unknowns": [],
            "capabilities": [{"capability_id": NAME, "clean_id": CLEAN_ID, "depends_on": [], "wave": 1,
                              "unknowns": []}]})

    def record_run(self, scenario_id: str, capture_doc: dict, steps: list[dict], name: str = NAME) -> Path:
        bind(self.c, self.c / "runs" / capture_doc["capture_id"] / "capture.json", capture_doc)
        path = self.c / "runs" / scenario_id / "scenario.json"
        return bind(self.c, path, scenario(scenario_id, capture_doc["capture_id"], steps, name))

    def reference(self, capture_doc: dict | None = None, steps: list[dict] | None = None) -> Path:
        return self.record_run(REF_ID, capture_doc or outside_capture(), steps or run_steps(OUTSIDE))

    def candidate(self, capture_doc: dict | None = None, steps: list[dict] | None = None, name: str = NAME) -> Path:
        return self.record_run(CAND_ID, capture_doc or inside_capture(), steps or run_steps(INSIDE, (6, 7)), name)

    def compare(self, reference: Path, candidate: Path):
        return self.run_recreate("scenario-compare", "--task", str(self.c), "--reference", str(reference),
                                 "--candidate", str(candidate), "--json")

    def compared(self, code: int, reference: Path | None = None, candidate: Path | None = None) -> dict:
        r = self.compare(reference or self.reference(), candidate or self.candidate())
        self.assertEqual(r.returncode, code, r.stdout + r.stderr)
        return json.loads(r.stdout)

    def refused(self, reference: Path, candidate: Path, words: str) -> None:
        r = self.compare(reference, candidate)
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn(words, r.stderr)
        self.assertFalse((self.c / "scenario-compare").exists())

    def record_path(self) -> Path:
        return self.c / "scenario-compare" / f"{REF_ID}_{CAND_ID}.json"

    def aspect(self, doc: dict, index: int, name: str) -> dict:
        return next(s for s in doc["steps"] if s["index"] == index)["aspects"][name]


class CompareResultTest(CompareTestCase):
    def test_2_runs_with_the_same_behavior_are_the_same_and_the_record_is_trusted(self) -> None:
        doc = self.compared(0)
        self.assertEqual((doc["status"], doc["counts"]["same"], doc["alignment_failures"]), ("same", 2, []))
        self.assertEqual(self.schema_errors(doc, "scenario-compare"), [])
        from intakelib.recreate import authority, state
        self.assertEqual(json.loads(authority.check(state.load(str(self.c)), self.record_path())), doc)

    def test_a_save_step_of_both_runs_is_compared_and_recorded(self) -> None:
        save = step(2, "save", {"name": "id", "json": "/id"}, evidence())
        doc = self.compared(0, self.reference(steps=[*run_steps(OUTSIDE), save]),
                            self.candidate(steps=[*run_steps(INSIDE, (6, 7)), save]))
        self.assertEqual([s["action"] for s in doc["steps"]], ["navigate", "assert", "save"])

    def test_the_record_holds_the_normalization_rules_and_their_digest(self) -> None:
        rules = self.compared(0)["normalization"]
        self.assertEqual(rules["sha256"], sha256(json.dumps(rules["rules"]).encode("utf-8")))
        self.assertEqual(rules["version"], 1)

    def test_the_record_names_the_digests_of_both_runs(self) -> None:
        reference, candidate = self.reference(), self.candidate()
        doc = self.compared(0, reference, candidate)
        self.assertEqual(doc["reference"]["sha256"], sha256(reference.read_bytes()))
        self.assertEqual(doc["candidate"]["capture_sha256"],
                         sha256((self.c / "runs" / CAND_CAPTURE / "capture.json").read_bytes()))
        self.assertEqual(doc["units"], [CLEAN_ID])

    def test_a_dom_assert_with_the_same_page_text_is_a_page_check(self) -> None:
        row = self.compared(0)["steps"][1]
        self.assertEqual((row["page_check"], row["result"], row["aspects"]["text"]["state"]), (True, "same", "same"))

    def test_other_page_text_is_a_difference(self) -> None:
        doc = self.compared(1, candidate=self.candidate(inside_capture(total="Total 4")))
        self.assertEqual((doc["status"], self.aspect(doc, 1, "text")["state"]), ("different", "different"))
        self.assertEqual(self.aspect(doc, 1, "network")["state"], "same")

    def test_other_accessibility_text_is_a_difference(self) -> None:
        doc = self.compared(1, candidate=self.candidate(inside_capture(label="Buy")))
        self.assertEqual(self.aspect(doc, 1, "accessibility")["state"], "different")
        self.assertEqual(self.aspect(doc, 1, "text")["state"], "same")

    def test_script_text_and_asset_requests_are_not_compared(self) -> None:
        doc = self.compared(0)
        self.assertEqual(self.aspect(doc, 0, "network")["excluded"], {"reference": 1, "candidate": 1})

    def test_an_extra_request_of_the_candidate_is_a_network_difference(self) -> None:
        cap = inside_capture()
        cap["http"].append(tx(9, 0, f"{INSIDE}/api/promo", {"code": "x"}))
        doc = self.compared(1, candidate=self.candidate(cap, run_steps(INSIDE, (6, 7, 9))))
        network = self.aspect(doc, 0, "network")
        self.assertEqual((network["state"], network["only_reference"]), ("different", []))
        self.assertEqual([row["path"] for row in network["only_candidate"]], ["/api/promo"])

    def test_another_response_body_is_a_network_difference(self) -> None:
        cap = inside_capture()
        cap["http"][1]["response_body"] = body({"total": 4, "items": 2})
        self.assertEqual(self.aspect(self.compared(1, candidate=self.candidate(cap)), 0, "network")["state"],
                         "different")

    def test_another_screenshot_digest_is_a_difference(self) -> None:
        ref = outside_capture()
        ref["screenshots"] = [shot_row(REF_CAPTURE, 3, 1, SHOT_A)]
        cand = inside_capture()
        cand["screenshots"] = [shot_row(CAND_CAPTURE, 3, 1, SHOT_B)]
        doc = self.compared(1, self.reference(ref, run_steps(OUTSIDE, shot=3)),
                            self.candidate(cand, run_steps(INSIDE, (6, 7), shot=3)))
        self.assertEqual(self.aspect(doc, 1, "screenshot")["state"], "different")

    def test_a_truncated_page_is_an_unknown_not_a_guess(self) -> None:
        cap = inside_capture()
        cap["dom"][1]["truncated"] = True
        doc = self.compared(1, candidate=self.candidate(cap))
        text = self.aspect(doc, 1, "text")
        self.assertEqual((doc["status"], text["state"], text["reason"]), ("unknown", "unknown", "dom-truncated"))

    def test_a_capture_that_dropped_records_makes_the_network_unknown(self) -> None:
        cap = inside_capture()
        cap["dropped"], cap["omitted"] = 2, {"budget": 2}
        network = self.aspect(self.compared(1, candidate=self.candidate(cap)), 0, "network")
        self.assertEqual((network["state"], network["reason"]), ("unknown", "capture-loss"))

    def test_a_step_that_passed_in_1_run_only_is_a_status_difference(self) -> None:
        steps = run_steps(INSIDE, (6, 7))
        steps[1] = step(1, "assert", dict(DOM_ASSERT), None)
        doc = self.compared(1, candidate=self.candidate(steps=steps))
        self.assertEqual(self.aspect(doc, 1, "status")["state"], "different")


class AlignmentTest(CompareTestCase):
    def test_a_step_in_the_reference_only_is_an_alignment_failure(self) -> None:
        doc = self.compared(1, candidate=self.candidate(steps=run_steps(INSIDE, (6, 7))[:1]))
        self.assertEqual(doc["alignment_failures"], [{"index": 1, "kind": "reference-only"}])
        self.assertEqual([s["index"] for s in doc["steps"]], [0])
        self.assertEqual((doc["status"], doc["counts"]["different"]), ("different", 0))

    def test_a_step_in_the_candidate_only_is_an_alignment_failure(self) -> None:
        extra = [*run_steps(INSIDE, (6, 7)), step(2, "click", {"selector": "#pay"}, evidence(dom=2))]
        doc = self.compared(1, candidate=self.candidate(steps=extra))
        self.assertEqual(doc["alignment_failures"], [{"index": 2, "kind": "candidate-only"}])

    def test_a_step_with_other_inputs_is_a_mismatch(self) -> None:
        steps = run_steps(INSIDE, (6, 7))
        steps[1]["inputs"]["text"] = "Total 9"
        doc = self.compared(1, candidate=self.candidate(steps=steps))
        self.assertEqual(doc["alignment_failures"], [{"index": 1, "kind": "step-mismatch"}])

    def test_a_navigate_url_aligns_across_the_2_origins(self) -> None:
        self.assertEqual(self.compared(0)["alignment_failures"], [])


class RefusalTest(CompareTestCase):
    def test_a_task_that_is_not_a_web_task_is_refused(self) -> None:
        (self.c / "task.json").write_text(json.dumps({k: v for k, v in MANIFEST.items() if k != "web"}))
        self.refused(self.reference(), self.candidate(), "web.origin")

    def test_the_same_run_twice_is_refused(self) -> None:
        reference = self.reference()
        self.refused(reference, reference, "same run")

    def test_runs_of_2_scenarios_are_refused(self) -> None:
        self.refused(self.reference(), self.candidate(name="checkout"), "name")

    def test_a_reference_that_does_not_start_on_the_outside_origin_is_refused(self) -> None:
        self.refused(self.reference(steps=run_steps(INSIDE)), self.candidate(), "reference")

    def test_a_candidate_that_visits_the_outside_origin_is_refused(self) -> None:
        self.refused(self.reference(), self.candidate(steps=run_steps(OUTSIDE, (6, 7))), "candidate")

    def test_a_run_with_no_authority_record_is_refused(self) -> None:
        reference = self.reference()
        loose = self.c / "runs" / "w-4000000000000004" / "scenario.json"
        loose.parent.mkdir()
        loose.write_bytes(self.candidate().read_bytes())
        self.refused(reference, loose, "no record")

    def test_a_run_changed_after_its_record_is_refused(self) -> None:
        candidate = self.candidate()
        candidate.write_bytes(candidate.read_bytes().replace(b"Total 3", b"Total 4"))
        self.refused(self.reference(), candidate, "changed after")

    def test_a_damaged_run_is_refused(self) -> None:
        candidate = bind(self.c, self.c / "runs" / CAND_ID / "scenario.json", b"{\"scenario_id\": ")
        self.refused(self.reference(), candidate, "not valid JSON")

    def test_a_run_outside_the_contaminated_side_is_refused(self) -> None:
        outside = self.tmp / "scenario.json"
        outside.write_bytes(self.candidate().read_bytes())
        self.refused(self.reference(), outside, "refused")

    def test_a_run_over_the_step_limit_is_refused(self) -> None:
        steps = [*run_steps(OUTSIDE), *(step(n, "wait", {"ms": 1}, evidence()) for n in range(2, 202))]
        self.refused(self.reference(steps=steps), self.candidate(), "200 steps")

    def test_a_run_nested_past_the_depth_limit_is_refused(self) -> None:
        nested: dict = {}
        for _ in range(70):
            nested = {"x": nested}
        doc = scenario(CAND_ID, CAND_CAPTURE, run_steps(INSIDE, (6, 7)))
        doc["extra"] = nested
        bind(self.c, self.c / "runs" / CAND_CAPTURE / "capture.json", inside_capture())
        candidate = bind(self.c, self.c / "runs" / CAND_ID / "scenario.json", doc)
        self.refused(self.reference(), candidate, "deeper than 64")


class PageCheckTest(CompareTestCase):
    def build_bundle(self, reference: Path) -> Path:
        r = self.run_recreate("standin", "build", "--task", str(self.c), "--scenario", str(reference))
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        return self.d / "standin" / "bundle.json"

    def replay(self, bundle: Path, *extra: str) -> tuple[int, dict]:
        r = self.run_recreate("standin", "replay", "--bundle", str(bundle), *extra)
        self.assertIn(r.returncode, (0, 1), r.stderr)
        return r.returncode, json.loads(r.stdout)["scenarios"][0]

    def page_replay(self, *extra: str) -> tuple[int, dict]:
        return self.replay(self.build_bundle(self.reference()), "--task", str(self.c), *extra)

    def test_without_a_comparison_the_dom_assert_stays_missing(self) -> None:
        code, result = self.page_replay()
        self.assertEqual((code, result["status"], result["missing"]), (1, "incomplete", [1]))
        self.assertEqual(result["pages"], [{"index": 1, "state": "missing", "reason": "no-comparison"}])

    def test_a_same_comparison_makes_the_dom_assert_checked(self) -> None:
        self.compared(0)
        code, result = self.page_replay()
        self.assertEqual((code, result["status"], result["missing"]), (0, "passed", []))
        self.assertEqual(result["pages"], [{"index": 1, "state": "checked", "reason": "page-compared"}])

    def test_a_replay_without_the_task_does_not_read_the_comparison(self) -> None:
        self.compared(0)
        code, result = self.replay(self.build_bundle(self.reference()))
        self.assertEqual((code, result["status"], result["pages"][0]["reason"]), (1, "incomplete", "no-comparison"))

    def test_a_page_difference_keeps_the_dom_assert_missing(self) -> None:
        self.compared(1, candidate=self.candidate(inside_capture(total="Total 4")))
        code, result = self.page_replay()
        self.assertEqual((code, result["pages"][0]["reason"]), (1, "page-differs"))

    def test_a_candidate_recorded_again_after_the_comparison_is_stale(self) -> None:
        self.compared(0)
        self.candidate(inside_capture(label="Other"))
        self.assertEqual(self.page_replay()[1]["pages"][0]["reason"], "no-comparison")

    def test_a_comparison_changed_after_its_record_is_refused(self) -> None:
        self.compared(0)
        path = self.record_path()
        doc = json.loads(path.read_text(encoding="utf-8"))
        doc["steps"][1]["result"] = "same"
        doc["steps"][0]["result"] = "different"
        path.write_text(json.dumps(doc), encoding="utf-8")
        bundle = self.build_bundle(self.reference())
        r = self.run_recreate("standin", "replay", "--bundle", str(bundle), "--task", str(self.c))
        self.assertEqual(r.returncode, 1, r.stderr)
        self.assertEqual(json.loads(r.stdout)["scenarios"][0]["pages"][0]["reason"], "no-comparison")
        self.assertIn("changed after", r.stderr)

    def test_a_twin_scenario_makes_the_binding_ambiguous(self) -> None:
        self.compared(0)
        twin = outside_capture(TWIN_CAPTURE, total="Total 8")
        self.record_run(TWIN_ID, twin, copy.deepcopy(run_steps(OUTSIDE)))
        self.assertEqual(self.page_replay()[1]["pages"][0]["reason"], "ambiguous-scenario")


if __name__ == "__main__":
    unittest.main()
