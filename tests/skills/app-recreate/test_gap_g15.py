from __future__ import annotations

import copy
import json
import unittest
from unittest import mock

from base import RecreateTestCase, bind, load_schema
from intakelib import index
from intakelib.recreate import cmd_standin, standin, state
from intakelib.task import TaskError

TASK_ID = "20261209-080000-a1b2c3"
ORIGIN = "https://notes.example.test"
CAPTURE_REL = "runs/w-00aa11bb22cc33dd/capture.json"
CREATED = "2026-12-09T08:00:00Z"
FIRST = {"id": 1, "text": "first note", "pinned": False}
SECOND = {"id": 2, "text": "second note", "pinned": False}
FOURTH = {"id": 4, "text": "fourth note", "pinned": False}
GONE = {"error": "gone"}
PINNED = {**FIRST, "pinned": True}


def body(value) -> dict | None:
    if value is None:
        return None
    text = value if isinstance(value, str) else json.dumps(value)
    return {"text": text, "bytes": len(text), "truncated": False, "binary": False}


def tx(seq: int, method: str, path: str, status: int | None, request=None, response=None) -> dict:
    return {
        "seq": seq, "step": None, "method": method, "url": ORIGIN + path, "status": status,
        "mime": "application/json", "redirects": [],
        "request_headers": [{"name": "Content-Type", "value": "application/json"}],
        "response_headers": [{"name": "Content-Type", "value": "application/json"}],
        "request_body": body(request), "response_body": body(response), "redacted": True,
    }


def capture(rows: list[dict]) -> dict:
    return {
        "capture_id": "w-00aa11bb22cc33dd", "task_id": TASK_ID, "created": CREATED, "source": "har",
        "origins": [ORIGIN], "redaction": {"redacted": True, "count": 0, "kinds": {}},
        "navigations": [], "dom": [], "console": [], "storage": {"seeded": None, "snapshots": []},
        "http": rows, "websocket": [], "screenshots": [], "scripts": [],
        "routes": {"discovered": [], "reached": []}, "coverage_unknowns": [], "excluded": 0, "dropped": 0,
    }


def numbered(*rows: tuple) -> list[dict]:
    return [tx(n, *row) for n, row in enumerate(rows, 1)]


def bundle_of(*rows: tuple, misses=cmd_standin.model_misses) -> dict:
    return standin.make_bundle([standin.Source(capture(numbered(*rows)))], CREATED, misses)


def withheld(bundle: dict) -> dict:
    return {(w["method"], w["template"]): (w["reason"], w["cause"]) for w in bundle["coverage"]["withheld"]}


def modes(bundle: dict) -> dict:
    return {(e["method"], e["template"]): e["mode"] for e in bundle["coverage"]["endpoints"]}


LIST = ("GET", "/api/notes", 200, None, [FIRST, SECOND])
CREATE = ("POST", "/api/notes", 201, {"text": "fourth note", "pinned": False}, FOURTH)
READ_NEW = ("GET", "/api/notes/4", 200, None, FOURTH)


class ConfirmedWriteTest(unittest.TestCase):
    def test_a_confirmed_write_is_stateful_and_not_withheld(self) -> None:
        bundle = bundle_of(LIST, CREATE, READ_NEW)
        self.assertEqual(modes(bundle)[("POST", "/api/notes")], "stateful")
        self.assertEqual(bundle["coverage"]["withheld"], [])

    def test_a_read_endpoint_is_never_withheld(self) -> None:
        bundle = bundle_of(("GET", "/api/profile", 200, None, {"name": "x"}))
        self.assertEqual(modes(bundle)[("GET", "/api/profile")], "static-replay")
        self.assertEqual(bundle["coverage"]["withheld"], [])

    def test_each_entry_names_its_endpoint_and_carries_the_fixed_hint(self) -> None:
        bundle = bundle_of(LIST, CREATE)
        entry = bundle["coverage"]["withheld"][0]
        endpoint = next(e for e in bundle["coverage"]["endpoints"] if e["endpoint_id"] == entry["endpoint"])
        self.assertEqual((entry["origin"], entry["method"], entry["template"]),
                         (endpoint["origin"], endpoint["method"], endpoint["template"]))
        self.assertEqual((entry["reason"], entry["hint"]), standin.WITHHELD[entry["cause"]])


class ReasonTest(unittest.TestCase):
    def test_a_create_with_no_later_read_has_no_observation(self) -> None:
        self.assertEqual(withheld(bundle_of(LIST, CREATE))[("POST", "/api/notes")],
                         ("no-observation", "no-observation"))

    def test_an_update_that_a_later_read_does_not_show_is_unconfirmed(self) -> None:
        bundle = bundle_of(LIST, CREATE, READ_NEW, ("PATCH", "/api/notes/1", 200, {"color": "red"}, {**FIRST, "color": "red"}),
                           ("GET", "/api/notes/1", 200, None, FIRST))
        self.assertEqual(withheld(bundle)[("PATCH", "/api/notes/{id}")], ("unconfirmed", "not-shown"))

    def test_an_update_that_changes_nothing_is_unconfirmed(self) -> None:
        bundle = bundle_of(LIST, CREATE, READ_NEW, ("PUT", "/api/notes/1", 200, {"pinned": False}, FIRST),
                           ("GET", "/api/notes/1", 200, None, FIRST))
        self.assertEqual(withheld(bundle)[("PUT", "/api/notes/{id}")], ("unconfirmed", "no-change"))

    def test_a_delete_that_a_later_read_still_shows_is_contradicted(self) -> None:
        bundle = bundle_of(LIST, CREATE, READ_NEW, ("DELETE", "/api/notes/1", 204, None, None),
                           ("GET", "/api/notes/1", 200, None, FIRST))
        self.assertEqual(withheld(bundle)[("DELETE", "/api/notes/{id}")], ("contradicted", "contradicted"))

    def test_an_update_that_a_later_read_shows_with_another_value_is_contradicted(self) -> None:
        bundle = bundle_of(LIST, CREATE, READ_NEW, ("PATCH", "/api/notes/1", 200, {"pinned": True}, PINNED),
                           ("GET", "/api/notes/1", 200, None, FIRST))
        self.assertEqual(withheld(bundle)[("PATCH", "/api/notes/{id}")], ("contradicted", "contradicted"))

    def test_a_create_that_a_later_item_read_does_not_find_is_contradicted(self) -> None:
        bundle = bundle_of(LIST, CREATE, ("GET", "/api/notes/4", 404, None, GONE))
        self.assertEqual(modes(bundle)[("POST", "/api/notes")], "static-replay")
        self.assertEqual(withheld(bundle)[("POST", "/api/notes")], ("contradicted", "contradicted"))

    def test_a_contradicted_write_is_not_stateful_when_another_write_confirms_it(self) -> None:
        bundle = bundle_of(LIST, CREATE, READ_NEW, ("PATCH", "/api/notes/1", 200, {"pinned": True}, PINNED),
                           ("GET", "/api/notes/1", 200, None, PINNED),
                           ("PATCH", "/api/notes/2", 200, {"pinned": True}, {**SECOND, "pinned": True}),
                           ("GET", "/api/notes/2", 200, None, SECOND))
        self.assertEqual(modes(bundle)[("PATCH", "/api/notes/{id}")], "static-replay")
        self.assertEqual(withheld(bundle)[("PATCH", "/api/notes/{id}")], ("contradicted", "contradicted"))

    def test_a_write_that_changes_another_path_has_a_side_effect(self) -> None:
        bundle = bundle_of(("GET", "/api/stats", 200, None, {"count": 2}),
                           ("POST", "/api/notes/1/archive", 200, None, {"ok": True}),
                           ("GET", "/api/stats", 200, None, {"count": 1}))
        self.assertEqual(withheld(bundle)[("POST", "/api/notes/{id}/archive")], ("side-effect", "side-effect"))

    def test_an_unchanged_other_path_is_no_side_effect(self) -> None:
        bundle = bundle_of(("GET", "/api/stats", 200, None, {"count": 2}),
                           ("POST", "/api/notes/1/archive", 200, None, {"ok": True}),
                           ("GET", "/api/stats", 200, None, {"count": 2}))
        self.assertEqual(withheld(bundle)[("POST", "/api/notes/{id}/archive")][0], "other")

    def test_a_change_after_the_next_write_is_no_side_effect_of_the_first(self) -> None:
        bundle = bundle_of(("GET", "/api/stats", 200, None, {"count": 2}),
                           ("POST", "/api/notes/1/archive", 200, None, {"ok": True}),
                           ("PUT", "/api/settings", 200, {"a": 1}, {"a": 1}),
                           ("GET", "/api/stats", 200, None, {"count": 1}))
        self.assertEqual(withheld(bundle)[("POST", "/api/notes/{id}/archive")][0], "other")
        self.assertEqual(withheld(bundle)[("PUT", "/api/settings")], ("side-effect", "side-effect"))


class OtherCauseTest(unittest.TestCase):
    def test_a_resource_without_an_id_field_is_other(self) -> None:
        bundle = bundle_of(("POST", "/api/feedback", 202, {"text": "ok"}, {"queued": True}))
        self.assertEqual(withheld(bundle)[("POST", "/api/feedback")], ("other", "no-id-key"))

    def test_a_write_to_a_record_never_seen_is_other(self) -> None:
        bundle = bundle_of(LIST, CREATE, READ_NEW, ("PUT", "/api/notes/9", 200, {"text": "x"}, {"id": 9, "text": "x"}))
        self.assertEqual(withheld(bundle)[("PUT", "/api/notes/{id}")], ("other", "unknown-state"))

    def test_a_create_of_an_existing_record_is_other(self) -> None:
        bundle = bundle_of(LIST, ("POST", "/api/notes", 201, {"text": "x"}, FIRST))
        self.assertEqual(withheld(bundle)[("POST", "/api/notes")], ("other", "create-existing"))

    def test_a_failed_create_is_an_error_branch(self) -> None:
        bundle = bundle_of(LIST, CREATE, READ_NEW, ("POST", "/api/notes", 422, {"text": ""}, {"error": "empty"}))
        self.assertEqual(withheld(bundle)[("POST", "/api/notes")], ("other", "error-branch"))

    def test_two_list_shapes_are_other(self) -> None:
        bundle = bundle_of(LIST, CREATE, READ_NEW, ("GET", "/api/notes", 200, None, {"items": [FIRST]}))
        self.assertEqual(withheld(bundle)[("POST", "/api/notes")], ("other", "mixed-shape"))

    def test_two_success_statuses_of_1_operation_are_other(self) -> None:
        bundle = bundle_of(LIST, CREATE, READ_NEW, ("POST", "/api/notes", 200, {"text": "five"},
                                                    {"id": 5, "text": "five"}))
        self.assertEqual(withheld(bundle)[("POST", "/api/notes")], ("other", "mixed-status"))

    def test_a_resource_that_the_replay_drops_is_other(self) -> None:
        bundle = bundle_of(LIST, CREATE, READ_NEW, misses=lambda b: {("origin-1", "/api/notes")})
        self.assertEqual(withheld(bundle)[("POST", "/api/notes")], ("other", "replay-mismatch"))

    def test_a_write_that_only_failed_is_other(self) -> None:
        bundle = bundle_of(LIST, CREATE, READ_NEW, ("DELETE", "/api/notes/9", 404, None, GONE))
        self.assertEqual(withheld(bundle)[("DELETE", "/api/notes/{id}")], ("other", "failed"))

    def test_a_write_with_only_a_query_string_is_other(self) -> None:
        bundle = bundle_of(("POST", "/api/search?q=a", 200, {"q": "a"}, {"hits": []}))
        self.assertEqual(withheld(bundle)[("POST", "/api/search")], ("other", "queried"))

    def test_a_write_to_a_path_that_is_no_collection_is_other(self) -> None:
        bundle = bundle_of(("PUT", "/api/settings", 200, {"a": 1}, {"a": 1}))
        self.assertEqual(withheld(bundle)[("PUT", "/api/settings")], ("other", "no-collection"))

    def test_a_write_with_no_usable_exchange_is_other(self) -> None:
        bundle = bundle_of(("POST", "/api/upload", None, {"a": 1}, None))
        self.assertEqual(modes(bundle)[("POST", "/api/upload")], "unmodeled")
        self.assertEqual(withheld(bundle)[("POST", "/api/upload")], ("other", "unusable"))


class BundleCheckTest(unittest.TestCase):
    def bundle(self) -> dict:
        return bundle_of(LIST, CREATE)

    def test_a_built_bundle_passes_the_schema(self) -> None:
        self.assertEqual(standin.schema_errors(self.bundle()), [])

    def test_a_bundle_without_the_list_still_passes(self) -> None:
        bundle = self.bundle()
        del bundle["coverage"]["withheld"]
        self.assertEqual(standin.schema_errors(bundle), [])

    def test_a_changed_hint_fails_the_schema(self) -> None:
        bundle = self.bundle()
        bundle["coverage"]["withheld"][0]["hint"] = "record the cart of user 1234 again"
        self.assertTrue(standin.schema_errors(bundle))

    def test_a_hint_of_another_cause_fails(self) -> None:
        bundle = self.bundle()
        bundle["coverage"]["withheld"][0]["hint"] = standin.WITHHELD["failed"][1]
        self.assertTrue(standin.schema_errors(bundle))

    def test_a_missing_entry_fails(self) -> None:
        bundle = self.bundle()
        bundle["coverage"]["withheld"] = []
        self.assertTrue(any("withheld" in e for e in standin.schema_errors(bundle)))

    def test_an_entry_for_a_stateful_endpoint_fails(self) -> None:
        bundle = bundle_of(LIST, CREATE, READ_NEW)
        endpoint = next(e for e in bundle["coverage"]["endpoints"] if e["method"] == "POST")
        bundle["coverage"]["withheld"] = [{
            "endpoint": endpoint["endpoint_id"], "origin": "origin-1", "method": "POST", "template": "/api/notes",
            "reason": "no-observation", "cause": "no-observation", "hint": standin.WITHHELD["no-observation"][1]}]
        self.assertTrue(any("withheld" in e for e in standin.schema_errors(bundle)))

    def test_an_entry_with_another_template_fails(self) -> None:
        bundle = self.bundle()
        bundle["coverage"]["withheld"][0]["template"] = "/api/other"
        self.assertTrue(standin.schema_errors(bundle))

    def test_a_repeated_entry_fails(self) -> None:
        bundle = self.bundle()
        bundle["coverage"]["withheld"].append(copy.deepcopy(bundle["coverage"]["withheld"][0]))
        self.assertTrue(standin.schema_errors(bundle))

    def test_the_schema_lists_each_hint_and_cause(self) -> None:
        item = load_schema("standin-bundle")["$defs"]["withheld"]["properties"]
        self.assertEqual(set(item["cause"]["enum"]), set(standin.WITHHELD))
        self.assertEqual(set(item["hint"]["enum"]), {h for _, h in standin.WITHHELD.values()})
        self.assertEqual(set(item["reason"]["enum"]), {r for r, _ in standin.WITHHELD.values()})


class BuildCommandTest(RecreateTestCase):
    def setUp(self) -> None:
        super().setUp()
        base = self.state / "app-recreate"
        self.c = base / "contaminated" / TASK_ID
        self.d = base / "drafts" / TASK_ID
        for sub in (self.c / "runs", self.d / "drafts", base / "clean" / TASK_ID / "handoff"):
            sub.mkdir(parents=True)
        (self.c / "task.json").write_text(json.dumps({"task_id": TASK_ID, "skill": "app-recreate",
                                                      "created": "2026-12-09T08:00:00+00:00", "phase": "gate1"}))
        bind(self.c, self.c / "inventory.json", {"task_id": TASK_ID, "source": {
            "kind": "git", "input": "https://example.invalid/n.git", "url": "https://example.invalid/n", "ref": None,
            "commit": "0" * 40, "archive_sha256": None}, "files": []})
        bind(self.c, self.c / "fingerprints.json", {"shingle_k": index.SHINGLE_K, "sample_mod": index.SAMPLE_MOD, "identifiers": [], "shingles": [],
                                                    "coverage": {"complete": True, "truncated": False,
                                                                 "fingerprinted": [CAPTURE_REL], "omitted": []}})
        self.capture = self.c / CAPTURE_REL

    def build(self) -> object:
        return self.run_recreate("standin", "build", "--task", str(self.c), "--capture", str(self.capture))

    def test_the_build_report_and_the_draft_hold_the_withheld_writes(self) -> None:
        bind(self.c, self.capture, capture(numbered(LIST, CREATE)))
        r = self.build()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        report = json.loads(r.stdout)
        draft = json.loads((self.d / "standin" / "bundle.json").read_text(encoding="utf-8"))
        self.assertEqual(withheld(report)[("POST", "/api/notes")], ("no-observation", "no-observation"))
        self.assertEqual(report["coverage"]["withheld"], draft["coverage"]["withheld"])

    def test_a_capture_changed_after_its_authority_entry_is_refused(self) -> None:
        bind(self.c, self.capture, capture(numbered(LIST, CREATE)))
        self.capture.write_text(json.dumps(capture(numbered(LIST, CREATE, READ_NEW))), encoding="utf-8")
        r = self.build()
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertFalse((self.d / "standin" / "bundle.json").exists())

    def test_a_damaged_capture_is_refused(self) -> None:
        bind(self.c, self.capture, {"task_id": TASK_ID, "redaction": {"redacted": True, "count": 0, "kinds": {}},
                                    "http": "not a list"})
        r = self.build()
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("web-capture.schema.json", r.stderr)

    def test_a_capture_over_the_size_limit_is_refused(self) -> None:
        bind(self.c, self.capture, capture(numbered(LIST, CREATE)))
        with mock.patch.object(standin, "CAPTURE_LIMIT", 64), self.assertRaises(TaskError):
            standin.load_captures(state.load(str(self.c)), [str(self.capture)], [])


if __name__ == "__main__":
    unittest.main()
