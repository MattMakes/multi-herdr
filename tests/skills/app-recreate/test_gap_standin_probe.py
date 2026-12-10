from __future__ import annotations

import argparse
import io
import json
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest import mock

from base import RecreateTestCase, bind
from intakelib import index
from intakelib.recreate import authority, cmd_standin_probe, standin_probe, state
from intakelib.task import TaskError

TASK_ID = "20261209-090000-a1b2c3"
ORIGIN = "https://notes.example.test"
ELSEWHERE = "https://media.example.test"
BUILT_REL = "runs/w-00000000000000a1/capture.json"
PROBE_REL = "runs/w-00000000000000b2/capture.json"
SECOND_REL = "runs/w-00000000000000c3/capture.json"
SCENARIO_REL = "runs/w-00000000000000b2/scenario.json"
RECORD_REL = "standin/probe.json"
SOURCE_TEXT = "def ledgerQuillFold(rows):\n    return sum(r.weight for r in rows)\n"
TASK_MANIFEST = {"task_id": TASK_ID, "skill": "app-recreate", "created": "2026-12-09T09:00:00+00:00", "phase": "gate1"}
INVENTORY = {
    "task_id": TASK_ID,
    "source": {"kind": "git", "input": "https://git.example.invalid/quill.git", "url": "https://git.example.invalid/quill",
               "ref": None, "commit": "a" * 40, "archive_sha256": None},
    "files": [{"path": "src/quill.py", "bytes": 10, "sha256": None, "language": "python", "role": "source"}],
}
FINGERPRINTS = {
    "shingle_k": index.SHINGLE_K, "sample_mod": index.SAMPLE_MOD,
    "identifiers": sorted({n for n in index.IDENT_RE.findall(SOURCE_TEXT) if index.is_distinctive(n)}),
    "shingles": sorted(index.shingles(SOURCE_TEXT)),
    "coverage": {"complete": True, "truncated": False, "fingerprinted": [BUILT_REL, PROBE_REL, SECOND_REL],
                 "omitted": []},
}
ALPHA = {"id": 1, "label": "alpha", "stamp": "2026-01-02T03:04:05Z"}
BETA = {"id": 2, "label": "beta", "stamp": "2026-01-02T03:05:00Z"}
GAMMA = {"id": 40, "label": "beta", "stamp": "2026-03-01T08:01:00Z"}
LIVE_ALPHA = {"id": 1, "label": "alpha", "stamp": "2026-03-01T08:00:00Z"}


def body(value) -> dict | None:
    if value is None:
        return None
    text = value if isinstance(value, str) else json.dumps(value)
    return {"text": text, "bytes": len(text), "truncated": False, "binary": False}


def tx(seq: int, method: str, path: str, status: int, request=None, response=None,
       mime: str | None = "application/json", origin: str = ORIGIN) -> dict:
    return {"seq": seq, "step": None, "method": method, "url": origin + path, "status": status, "mime": mime,
            "redirects": [], "request_headers": [{"name": "Content-Type", "value": "application/json"}],
            "response_headers": [], "request_body": body(request), "response_body": body(response),
            "redacted": True}


def built_rows() -> list[dict]:
    return [
        tx(1, "GET", "/v1/notes", 200, response=[ALPHA]),
        tx(2, "POST", "/v1/notes", 201, request={"label": "beta"}, response=BETA),
        tx(3, "GET", "/v1/notes/2", 200, response=BETA),
        tx(4, "DELETE", "/v1/notes/2", 204, mime=None),
        tx(5, "GET", "/v1/notes/2", 404, response={"error": "gone"}),
        tx(6, "GET", "/v1/status", 200, response={"ok": True}),
    ]


def agreeing_rows() -> list[dict]:
    return [
        tx(1, "GET", "/v1/notes", 200, response=[LIVE_ALPHA]),
        tx(2, "POST", "/v1/notes", 201, request={"label": "beta"}, response=GAMMA),
        tx(3, "GET", "/v1/notes/40", 200, response=GAMMA),
        tx(4, "GET", "/v1/notes", 200, response=[LIVE_ALPHA, GAMMA]),
    ]


def mixed_rows() -> list[dict]:
    return agreeing_rows() + [
        tx(5, "GET", "/v1/status", 200, response={"ok": False}),
        tx(6, "GET", "/v1/other", 200, response={"x": 1}),
    ]


def capture(rows: list[dict], capture_id: str = "w-00000000000000b2") -> dict:
    return {
        "capture_id": capture_id, "task_id": TASK_ID, "created": "2026-12-09T10:00:00Z", "source": "har",
        "origins": [ORIGIN], "redaction": {"redacted": True, "count": 0, "kinds": {}},
        "navigations": [], "dom": [], "console": [], "storage": {"seeded": None, "snapshots": []},
        "http": rows, "websocket": [], "screenshots": [], "scripts": [], "routes": {"discovered": [], "reached": []},
        "coverage_unknowns": [], "excluded": 0, "dropped": 0,
    }


def scenario(capture_rel: str) -> dict:
    return {"scenario_id": "w-2222222222222222", "task_id": TASK_ID, "name": "notes", "capture": capture_rel,
            "created": "2026-12-09T10:00:00Z", "status": "passed",
            "steps": [{"index": 0, "action": "navigate", "target": "/", "status": "passed", "error": None,
                       "evidence": {"url": None, "http": [], "console": [], "navigations": [], "dom": None,
                                    "storage": None, "screenshot": None}}],
            "teardown": {"disposed": True}, "coverage_unknowns": [],
            "redaction": {"redacted": True, "count": 0, "kinds": {}}}


def endpoint(record: dict, method: str, template: str) -> dict:
    return next(e for e in record["endpoints"] if (e["method"], e["template"]) == (method, template))


class ProbeTestCase(RecreateTestCase):
    def setUp(self) -> None:
        super().setUp()
        base = self.state / "app-recreate"
        self.c = base / "contaminated" / TASK_ID
        self.k = base / "clean" / TASK_ID
        (self.c / "runs").mkdir(parents=True)
        (base / "drafts" / TASK_ID).mkdir(parents=True)
        self.k.mkdir(parents=True)
        (self.c / "task.json").write_text(json.dumps(TASK_MANIFEST), encoding="utf-8")
        bind(self.c, self.c / "inventory.json", INVENTORY)
        bind(self.c, self.c / "fingerprints.json", FINGERPRINTS)
        self.bundle_path = self.k / "standin" / "bundle.json"

    def task(self):
        return state.load(str(self.c))

    def publish(self, rows: list[dict] | None = None) -> None:
        bind(self.c, self.c / BUILT_REL, capture(built_rows() if rows is None else rows, "w-00000000000000a1"))
        r = self.run_recreate("standin", "build", "--task", str(self.c), "--capture", str(self.c / BUILT_REL))
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        draft = self.state / "app-recreate" / "drafts" / TASK_ID / "standin" / "bundle.json"
        bind(self.c, self.bundle_path, draft.read_bytes())

    def given(self, rows: list[dict], rel: str = PROBE_REL, capture_id: str = "w-00000000000000b2") -> str:
        bind(self.c, self.c / rel, capture(rows, capture_id))
        return str(self.c / rel)

    def probe(self, *args: str, built: tuple[str, ...] = ("--built-capture", BUILT_REL)):
        resolved = [str(self.c / a) if a.startswith("runs/") else a for a in built]
        return self.run_recreate("standin-probe", "--task", str(self.c), *args, *resolved)

    def measured(self, *args: str, code: int) -> dict:
        r = self.probe(*args)
        self.assertEqual(r.returncode, code, r.stdout + r.stderr)
        return self.record()

    def record(self) -> dict:
        return json.loads((self.c / RECORD_REL).read_text(encoding="utf-8"))

    def refused(self, *args: str, built: tuple[str, ...] = ("--built-capture", BUILT_REL)) -> str:
        r = self.probe(*args, built=built)
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertFalse((self.c / RECORD_REL).exists())
        return r.stderr

    def in_process(self, probes: list[str]) -> int:
        args = argparse.Namespace(task=str(self.c), probe_capture=probes, probe_scenario=[],
                                  built_capture=[str(self.c / BUILT_REL)], built_scenario=[])
        with redirect_stdout(io.StringIO()):
            return cmd_standin_probe.run(args)


class MeasureTest(ProbeTestCase):
    def test_a_probe_that_matches_the_stand_in_agrees_and_exits_0(self) -> None:
        self.publish()
        record = self.measured("--probe-capture", self.given(agreeing_rows()), code=0)
        self.assertEqual((record["status"], record["counts"]["agrees"]), ("agrees", 4))
        self.assertEqual(self.schema_errors(record, "standin-probe"), [])

    def test_a_record_lists_each_endpoint_with_its_verdict(self) -> None:
        self.publish()
        record = self.measured("--probe-capture", self.given(mixed_rows()), code=1)
        self.assertEqual(record["status"], "differs")
        self.assertEqual(endpoint(record, "GET", "/v1/notes/{id}")["status"], "agrees")
        self.assertEqual(endpoint(record, "GET", "/v1/status")["paths"], ["$.ok"])
        self.assertEqual(endpoint(record, "GET", "/v1/other")["reasons"], ["not-recorded"])

    def test_an_endpoint_that_no_probe_sends_is_unprobed(self) -> None:
        self.publish()
        record = self.measured("--probe-capture", self.given(agreeing_rows()), code=0)
        self.assertEqual(record["unprobed"], ["e4", "e5"])

    def test_the_record_is_recorded_in_the_authority_root_with_the_bundle_digest(self) -> None:
        self.publish()
        self.measured("--probe-capture", self.given(agreeing_rows()), code=0)
        doc = authority.trusted(self.task(), self.c / RECORD_REL).doc
        self.assertEqual(doc["bundle_sha256"], authority.trusted(self.task(), self.bundle_path).sha256)

    def test_a_record_changed_after_its_authority_entry_is_refused(self) -> None:
        self.publish()
        self.measured("--probe-capture", self.given(agreeing_rows()), code=0)
        path = self.c / RECORD_REL
        path.write_text(path.read_text(encoding="utf-8").replace('"agrees"', '"differs"', 1), encoding="utf-8")
        with self.assertRaises(authority.AuthorityRefused):
            authority.check(self.task(), path)

    def test_a_server_assigned_id_is_translated_in_a_later_request(self) -> None:
        self.publish()
        rows = agreeing_rows()[:2] + [tx(3, "GET", "/v1/notes/40", 200, response=GAMMA)]
        record = self.measured("--probe-capture", self.given(rows), code=0)
        self.assertEqual(endpoint(record, "GET", "/v1/notes/{id}")["counts"]["agrees"], 1)

    def test_a_wrong_id_in_a_later_answer_differs(self) -> None:
        self.publish()
        rows = agreeing_rows()[:2] + [tx(3, "GET", "/v1/notes/40", 200, response={**GAMMA, "id": 41})]
        record = self.measured("--probe-capture", self.given(rows), code=1)
        self.assertEqual(endpoint(record, "GET", "/v1/notes/{id}")["paths"], ["$.id"])

    def test_a_clock_value_in_another_format_differs(self) -> None:
        self.publish()
        rows = [tx(1, "GET", "/v1/notes", 200, response=[{**LIVE_ALPHA, "stamp": "2026-03-01"}])]
        record = self.measured("--probe-capture", self.given(rows), code=1)
        self.assertEqual(endpoint(record, "GET", "/v1/notes")["paths"], ["$[0].stamp"])

    def test_a_list_of_another_length_differs_at_its_length(self) -> None:
        self.publish()
        rows = [tx(1, "GET", "/v1/notes", 200, response=[LIVE_ALPHA, {**LIVE_ALPHA, "id": 9, "label": "x"}])]
        record = self.measured("--probe-capture", self.given(rows), code=1)
        self.assertEqual(endpoint(record, "GET", "/v1/notes")["paths"], ["$[#]"])

    def test_a_changed_status_and_media_type_differ(self) -> None:
        self.publish()
        rows = [tx(1, "GET", "/v1/status", 202, response='"ok"', mime="text/plain")]
        record = self.measured("--probe-capture", self.given(rows), code=1)
        self.assertEqual(endpoint(record, "GET", "/v1/status")["paths"], ["status", "mime", "body"])

    def test_an_origin_that_built_nothing_is_not_served(self) -> None:
        self.publish()
        rows = [tx(1, "GET", "/v1/notes", 200, response=[LIVE_ALPHA], origin=ELSEWHERE)]
        record = self.measured("--probe-capture", self.given(rows), code=1)
        row = record["endpoints"][0]
        self.assertEqual((row["origin"], row["status"], row["reasons"]), (None, "not-served", ["unknown-origin"]))

    def test_each_probe_starts_from_a_reset_state(self) -> None:
        self.publish()
        rows = [tx(1, "POST", "/v1/notes", 201, request={"label": "beta"}, response=GAMMA)]
        first = self.given(rows)
        second = self.given(rows, SECOND_REL, "w-00000000000000c3")
        record = self.measured("--probe-capture", first, "--probe-capture", second, code=0)
        self.assertEqual(endpoint(record, "POST", "/v1/notes")["counts"]["agrees"], 2)

    def test_a_probe_scenario_replays_the_capture_that_it_names(self) -> None:
        self.publish()
        self.given(agreeing_rows())
        bind(self.c, self.c / SCENARIO_REL, scenario(PROBE_REL))
        record = self.measured("--probe-scenario", str(self.c / SCENARIO_REL), code=0)
        self.assertEqual(record["probes"][0]["input"], SCENARIO_REL)

    def test_an_excluded_probe_exchange_is_skipped_and_counted(self) -> None:
        self.publish()
        rows = agreeing_rows() + [tx(5, "GET", "/v1/status", 200, response="{not json")]
        record = self.measured("--probe-capture", self.given(rows), code=0)
        self.assertEqual(record["probes"][0]["skipped"], {"malformed": 1})

    def test_a_probe_with_no_usable_exchange_is_empty(self) -> None:
        self.publish()
        rows = [tx(1, "GET", "/v1/status", 200, response="{not json")]
        record = self.measured("--probe-capture", self.given(rows), code=1)
        self.assertEqual((record["status"], record["counts"]["exchanges"]), ("empty", 0))


class RefusalTest(ProbeTestCase):
    def test_a_probe_that_built_the_stand_in_is_refused(self) -> None:
        self.publish()
        self.assertIn("built the stand-in", self.refused("--probe-capture", str(self.c / BUILT_REL)))

    def test_no_published_bundle_is_refused(self) -> None:
        bind(self.c, self.c / BUILT_REL, capture(built_rows(), "w-00000000000000a1"))
        self.assertIn("standin publish", self.refused("--probe-capture", self.given(agreeing_rows())))

    def test_a_bundle_changed_after_its_record_is_refused(self) -> None:
        self.publish()
        self.bundle_path.write_text(self.bundle_path.read_text(encoding="utf-8") + " ", encoding="utf-8")
        self.assertIn("bundle.json", self.refused("--probe-capture", self.given(agreeing_rows())))

    def test_a_damaged_bundle_is_refused(self) -> None:
        self.publish()
        bind(self.c, self.bundle_path, b'{"format": "standin-bundle/1"}')
        self.assertIn("standin-bundle", self.refused("--probe-capture", self.given(agreeing_rows())))

    def test_a_probe_changed_after_its_record_is_refused(self) -> None:
        self.publish()
        given = Path(self.given(agreeing_rows()))
        given.write_text(given.read_text(encoding="utf-8") + " ", encoding="utf-8")
        self.assertIn(PROBE_REL, self.refused("--probe-capture", str(given)))

    def test_a_probe_that_is_not_redacted_is_refused(self) -> None:
        self.publish()
        doc = {**capture(agreeing_rows()), "redaction": {"redacted": False, "count": 0, "kinds": {}}}
        bind(self.c, self.c / PROBE_REL, doc)
        self.assertIn("not redacted", self.refused("--probe-capture", str(self.c / PROBE_REL)))

    def test_build_inputs_that_do_not_give_the_bundle_are_refused(self) -> None:
        self.publish()
        probe = self.given(agreeing_rows())
        other = self.given(mixed_rows(), SECOND_REL, "w-00000000000000c3")
        stderr = self.refused("--probe-capture", probe, built=("--built-capture", other))
        self.assertIn("last standin build", stderr)

    def test_a_run_without_a_probe_is_refused(self) -> None:
        self.publish()
        self.assertIn("probe", self.refused())

    def test_a_run_without_a_build_input_is_refused(self) -> None:
        self.publish()
        self.assertIn("built", self.refused("--probe-capture", self.given(agreeing_rows()), built=()))

    def test_a_refused_run_removes_the_earlier_record(self) -> None:
        self.publish()
        probe = self.given(agreeing_rows())
        self.measured("--probe-capture", probe, code=0)
        self.refused("--probe-capture", str(self.c / BUILT_REL))


class LimitTest(ProbeTestCase):
    def test_more_probes_than_the_limit_are_refused(self) -> None:
        self.publish()
        probe = self.given(agreeing_rows())
        args = [a for _ in range(standin_probe.MAX_PROBES + 1) for a in ("--probe-capture", probe)]
        self.assertIn(str(standin_probe.MAX_PROBES), self.refused(*args))

    def test_more_exchanges_than_the_limit_are_refused(self) -> None:
        self.publish()
        probe = self.given(agreeing_rows())
        with mock.patch.object(standin_probe, "MAX_EXCHANGES", 3), self.assertRaises(TaskError) as caught:
            self.in_process([probe])
        self.assertIn("3", str(caught.exception))

    def test_a_full_id_map_is_an_explicit_unknown(self) -> None:
        self.publish()
        probe = self.given(agreeing_rows())
        with mock.patch.object(standin_probe, "MAX_IDS", 0):
            self.assertEqual(self.in_process([probe]), 1)
        self.assertTrue(any("id map" in line for line in self.record()["unknowns"]))

    def test_paths_over_the_limit_are_counted_not_listed(self) -> None:
        self.publish()
        rows = [tx(1, "GET", "/v1/status", 200, response={"ok": True, "a": 1, "b": 2, "c": 3})]
        with mock.patch.object(standin_probe, "MAX_PATHS", 1):
            self.assertEqual(self.in_process([self.given(rows)]), 1)
        row = endpoint(self.record(), "GET", "/v1/status")
        self.assertEqual((len(row["paths"]), row["paths_omitted"]), (1, 2))


if __name__ == "__main__":
    unittest.main()
